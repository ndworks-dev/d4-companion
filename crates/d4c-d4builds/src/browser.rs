//! Renders a d4builds page in a local headless Chromium (Edge or Chrome) and
//! extracts each tab with `extract.js`. Only reads the public page, like a
//! visitor would; no account or API access.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use d4c_core::i18n::t;
use headless_chrome::{Browser, LaunchOptions, Tab};
use serde::de::DeserializeOwned;

use crate::raw::{
    RawGear, RawMercenaries, RawParagon, RawSkillNode, RawVariant, RawVariantList, RawWarPlan,
};

const EXTRACT_JS: &str = include_str!("extract.js");
const TAB_SETTLE: Duration = Duration::from_millis(1500);
/// Longest wait for a War Plan tree to replace the previous one.
const WAR_PLAN_TIMEOUT: Duration = Duration::from_secs(8);
const VARIANT_BUTTON: &str = ".build-variant-dropdown .dropdown__button";

fn browser_path() -> Option<PathBuf> {
    let candidates = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    ];
    let local = std::env::var("LOCALAPPDATA")
        .ok()
        .map(|l| PathBuf::from(l).join(r"Google\Chrome\Application\chrome.exe"));
    candidates
        .iter()
        .map(PathBuf::from)
        .chain(local)
        .find(|p| p.exists())
}

pub struct Page {
    _browser: Browser,
    tab: std::sync::Arc<Tab>,
}

/// Starts the local Edge or Chrome and opens `url` in a new tab. `headless`
/// false shows a normal browser window, for sites that only serve pages to one.
pub fn launch(url: &str, headless: bool, site: &str) -> Result<(Browser, std::sync::Arc<Tab>)> {
    let path = browser_path().with_context(|| {
        d4c_core::tr!(
            "Microsoft Edge or Google Chrome is required to import from {site}",
            "Microsoft Edge ou Google Chrome é necessário para importar do {site}"
        )
    })?;
    let browser = Browser::new(
        LaunchOptions::default_builder()
            .path(Some(path))
            .headless(headless)
            .window_size(Some(if headless { (1600, 1000) } else { (1100, 800) }))
            .idle_browser_timeout(Duration::from_secs(180))
            .build()?,
    )
    .context(t("opening the browser", "abrindo o navegador"))?;
    let tab = browser.new_tab()?;
    tab.set_default_timeout(Duration::from_secs(45));
    tab.navigate_to(url)?.wait_until_navigated()?;
    Ok((browser, tab))
}

impl Page {
    pub fn open(url: &str) -> Result<Self> {
        let (browser, tab) = launch(url, true, "d4builds")?;
        tab.wait_for_element(".builder__stats__list").context(t(
            "the page does not look like a d4builds build",
            "a página não parece ser uma build do d4builds",
        ))?;
        Ok(Self {
            _browser: browser,
            tab,
        })
    }

    fn extract<T: DeserializeOwned>(&self, what: &str) -> Result<T> {
        let script = EXTRACT_JS.replace("\"TAB\"", &format!("\"{what}\""));
        let value = self
            .tab
            .evaluate(&script, false)?
            .value
            .context("script returned nothing")?;
        let json = value.as_str().context("script did not return a string")?;
        serde_json::from_str(json).with_context(|| format!("parsing the {what} tab"))
    }

    /// Clicks a navigation tab by its label ("Skill Tree", "Paragon"...) and
    /// waits for an element only that tab renders.
    fn open_tab(&self, label: &str, ready: &str) -> Result<()> {
        let links = self.tab.find_elements(".builder__navigation__link")?;
        for link in links {
            if link.get_inner_text()?.trim().eq_ignore_ascii_case(label) {
                link.click()?;
                self.tab.wait_for_element(ready).with_context(|| {
                    d4c_core::tr!("the {label} tab did not load", "a aba {label} não carregou")
                })?;
                // Let the tab finish rendering (lists fill in over a few frames).
                std::thread::sleep(Duration::from_millis(700));
                return Ok(());
            }
        }
        bail!(d4c_core::tr!(
            "{label} tab not found",
            "aba {label} não encontrada"
        ))
    }

    /// Variant names and the one shown when the page opened.
    pub fn variants(&self) -> Result<(Vec<String>, Option<String>)> {
        if let Ok(button) = self.tab.find_element(VARIANT_BUTTON) {
            let _ = button.click();
            std::thread::sleep(Duration::from_millis(500));
        }
        let list: RawVariantList = self.extract("variants").unwrap_or_default();
        // Close the list again.
        if let Ok(button) = self.tab.find_element(VARIANT_BUTTON) {
            let _ = button.click();
            std::thread::sleep(Duration::from_millis(300));
        }
        let names = list
            .names
            .into_iter()
            .flatten()
            .filter(|n| !n.is_empty())
            .collect();
        Ok((names, list.current))
    }

    pub fn select_variant(&self, index: usize) -> Result<()> {
        self.tab.find_element(VARIANT_BUTTON)?.click()?;
        std::thread::sleep(Duration::from_millis(500));
        let options = self
            .tab
            .find_elements(".build-variant-dropdown .dropdown__option")?;
        options
            .get(index)
            .context(t("variant not found", "variante não encontrada"))?
            .click()?;
        std::thread::sleep(TAB_SETTLE);
        Ok(())
    }

    /// Reads every tab of the variant currently shown.
    pub fn read_variant(&self, name: String) -> Result<RawVariant> {
        self.open_tab("Gear & Skills", ".builder__stats__list")?;
        let gear: RawGear = self.extract("gear")?;
        self.open_tab("Skill Tree", ".viewer-node")?;
        let skills: Vec<RawSkillNode> = self.extract("skills")?;
        self.open_tab("Paragon", ".paragon__board__tile")?;
        let paragon: RawParagon = self.extract("paragon")?;
        self.open_tab("Mercenaries", ".skill__tree--merc")?;
        let mercenaries: RawMercenaries = self.extract("mercenaries")?;
        // Older builds have no War Plans tab.
        let war_plans = self.read_war_plans().unwrap_or_default();
        self.open_tab("Gear & Skills", ".builder__stats__list")?;
        Ok(RawVariant {
            name,
            gear,
            skills,
            paragon,
            mercenaries,
            war_plans,
        })
    }

    /// Reads every tree of the War Plans tab, picking them one by one.
    fn read_war_plans(&self) -> Result<Vec<RawWarPlan>> {
        self.open_tab("War Plans", ".warplan-tab")?;
        let count = self.tab.find_elements(".warplan-tab")?.len();
        let mut shown: RawWarPlan = self.extract("warplans")?;
        let mut plans = Vec::new();
        for i in 0..count {
            let pick = format!(
                "(() => {{ const t = document.querySelectorAll('.warplan-tab')[{i}]; \
                 if (!t) return 'missing'; if (t.classList.contains('active')) return 'active'; \
                 t.click(); return 'clicked'; }})()"
            );
            let picked = self.tab.evaluate(&pick, false)?.value;
            match picked.as_ref().and_then(|v| v.as_str()) {
                Some("active") => {}
                Some("clicked") => {
                    // The tree takes a moment to be replaced; wait until it is.
                    let started = std::time::Instant::now();
                    loop {
                        std::thread::sleep(Duration::from_millis(250));
                        let now: RawWarPlan = self.extract("warplans")?;
                        let replaced = !now.layout.is_empty() && now.layout != shown.layout;
                        if replaced || started.elapsed() > WAR_PLAN_TIMEOUT {
                            break;
                        }
                    }
                    // Let the ranks and the leveling path fill in.
                    std::thread::sleep(Duration::from_millis(300));
                }
                _ => continue,
            }
            shown = self.extract("warplans")?;
            plans.push(shown.clone());
        }
        Ok(plans)
    }
}
