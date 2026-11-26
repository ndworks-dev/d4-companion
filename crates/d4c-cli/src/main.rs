use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use d4c_core::{Affix, Build, Named, Profile, SkillNodeKind, humanize_id};
use d4c_data::GameData;

#[derive(Parser)]
#[command(name = "d4c", version, about = "Diablo 4 build companion")]
struct Cli {
    /// Re-download game data even if the cached copy is recent.
    #[arg(long, global = true)]
    refresh_data: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Import a build from a Maxroll planner or build guide link and print it.
    Import {
        /// Planner link, build guide link or planner id.
        input: String,
        /// Profile to show, by name ("Endgame") or 1-based index. Defaults to the link's profile.
        #[arg(short, long)]
        profile: Option<String>,
        /// Print every paragon stage instead of only the last one.
        #[arg(long)]
        all_steps: bool,
        /// Print the resolved build as JSON.
        #[arg(long)]
        json: bool,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Import {
            input,
            profile,
            all_steps,
            json,
        } => {
            let client = d4c_data::http_client()?;
            let data = GameData::load(&d4c_data::default_cache_dir(), cli.refresh_data)?;
            let planner = d4c_maxroll::resolve_input(&input, &client)?;
            let (build, default_profile) = d4c_maxroll::import(&planner, &data, &client)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&build)?);
                return Ok(());
            }
            let index = match profile {
                Some(p) => pick_profile(&build, &p)?,
                None => default_profile,
            };
            print_build(&build, index, all_steps);
        }
    }
    Ok(())
}

fn pick_profile(build: &Build, wanted: &str) -> Result<usize> {
    if let Ok(n) = wanted.parse::<usize>()
        && (1..=build.profiles.len()).contains(&n)
    {
        return Ok(n - 1);
    }
    if let Some(i) = build
        .profiles
        .iter()
        .position(|p| p.name.eq_ignore_ascii_case(wanted))
    {
        return Ok(i);
    }
    let names: Vec<_> = build.profiles.iter().map(|p| p.name.as_str()).collect();
    bail!(
        "profile '{wanted}' not found; available: {}",
        names.join(", ")
    )
}

fn print_build(build: &Build, index: usize, all_steps: bool) {
    println!("{} ({})", build.name, build.class);
    println!("{}", build.source.url);
    let names: Vec<String> = build
        .profiles
        .iter()
        .enumerate()
        .map(|(i, p)| {
            if i == index {
                format!("[{}]", p.name)
            } else {
                p.name.clone()
            }
        })
        .collect();
    println!("Profiles: {}\n", names.join(" | "));

    let Some(profile) = build.profiles.get(index) else {
        return;
    };
    print_items(profile);
    print_skills(profile);
    print_paragon(profile, all_steps);
    print_mercenaries(profile);
}

fn section(title: &str) {
    println!(
        "== {title} {}",
        "=".repeat(60usize.saturating_sub(title.len()))
    );
}

fn affix_line(a: &Affix) -> String {
    let text = a
        .text
        .clone()
        .unwrap_or_else(|| format!("? unknown affix {}", a.id));
    if a.greater {
        format!("* {text}  (greater)")
    } else {
        format!("  {text}")
    }
}

fn print_items(p: &Profile) {
    section("Items");
    for item in &p.items {
        let name = item
            .name
            .clone()
            .unwrap_or_else(|| humanize_id(&item.game_id));
        println!("{:<15} {} [{:?}]", item.slot.label(), name, item.rarity);
        for (i, a) in item.affixes.iter().enumerate() {
            println!("   {:>2}. {}", i + 1, affix_line(a));
        }
        for a in &item.tempered {
            println!("   tmp {}", affix_line(a));
        }
        for asp in &item.aspects {
            let name = asp
                .name
                .clone()
                .unwrap_or_else(|| format!("? aspect {}", asp.id));
            println!("   asp {name}");
        }
        if !item.sockets.is_empty() {
            println!("   sockets: {}", item.sockets.join(", "));
        }
    }
    println!();
}

fn names(list: &[Named]) -> String {
    list.iter()
        .map(|n| n.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn print_skills(p: &Profile) {
    section("Skills");
    println!("Skill bar:    {}", names(&p.skill_bar));
    println!("Enchantments: {}", names(&p.enchantments));
    for step in &p.skill_steps {
        let total: u32 = step.nodes.iter().map(|n| n.rank).sum();
        println!("\n-- {} ({} points)", step.name, total);
        let taken: Vec<_> = step.nodes.iter().filter(|n| n.rank > 0).collect();
        for skill in taken.iter().filter(|n| n.kind == SkillNodeKind::Skill) {
            let upgrades: Vec<&str> = taken
                .iter()
                .filter(|m| m.kind == SkillNodeKind::Upgrade && m.power == skill.power)
                .map(|m| m.name.as_str())
                .collect();
            println!(
                "   {:>2}x {:<20} {}",
                skill.rank,
                skill.name,
                upgrades.join(" / ")
            );
        }
        let passives: Vec<String> = taken
            .iter()
            .filter(|n| matches!(n.kind, SkillNodeKind::Passive | SkillNodeKind::Other))
            .map(|n| format!("{}x {}", n.rank, n.name))
            .collect();
        if !passives.is_empty() {
            println!("   passives: {}", passives.join(", "));
        }
    }
    println!();
}

fn print_paragon(p: &Profile, all_steps: bool) {
    section("Paragon");
    let steps: Vec<_> = if all_steps {
        p.paragon_steps.iter().collect()
    } else {
        p.paragon_steps.last().into_iter().collect()
    };
    for step in steps {
        println!("-- {}", step.name);
        for b in &step.boards {
            let glyph = b
                .glyph
                .as_ref()
                .map(|g| format!("glyph {} (lvl {})", g.name, g.level))
                .unwrap_or_else(|| "no glyph".into());
            println!(
                "   {:<22} rot {:>3}°  {:>3} nodes  {}",
                b.name,
                b.rotation,
                b.nodes.len(),
                glyph
            );
            if !b.notable_nodes.is_empty() {
                println!("      notable: {}", names(&b.notable_nodes));
            }
        }
    }
    println!();
}

fn print_mercenaries(p: &Profile) {
    section("Mercenaries");
    let Some(m) = &p.mercenary else {
        println!("(none)\n");
        return;
    };
    println!("Main:          {}", m.main.name);
    for s in &m.main_skills {
        println!("   - {}", s.name);
    }
    if let Some(r) = &m.reinforcement {
        let skill = m
            .reinforcement_skill
            .as_ref()
            .map_or("?", |s| s.name.as_str());
        println!("Reinforcement: {} -> {}", r.name, skill);
    }
    println!();
}
