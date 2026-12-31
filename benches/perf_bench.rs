use std::fs;
use std::hint::black_box;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use criterion::{Criterion, criterion_group, criterion_main};

use agent_skill_palette::config::{AppConfig, StateStore};
use agent_skill_palette::fuzzy::fuzzy_score;
use agent_skill_palette::i18n_vi::ViLocaleMap;
use agent_skill_palette::skill_index::{SkillIndex, parse_skill_file, scan_global_sources_only};

fn make_temp_dir(tag: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("asp-bench-{tag}-{stamp}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn build_synthetic_flag_body(kb: usize) -> String {
    let mut s = String::from(
        "| Mode | Flag | Description |\n|---|---|---|\n| Fast | `--fast` | Skip deep research pass and go straight to output |\n| Hard | `--hard` | Run thorough multi-pass verification before acting |\n| Mode | `--mode` | Output mode selection across pipelines |\n\n",
    );
    while s.len() < kb * 1024 {
        s.push_str("## Section\nDetailed documentation paragraph explaining workflow guidelines, invariants, and examples.\n\n");
    }
    s
}

fn bench_parse_skill_file(c: &mut Criterion) {
    let dir = make_temp_dir("parse");
    let no_flag_path = dir.join("no-flags.md");
    let with_flag_path = dir.join("with-flags.md");

    let mut no_flag_content = String::from(
        "---\nname: sample-helper\ncategory: engineering\ndescription: Concise helper skill without any command line flags\nuser-invocable: true\n---\n\n",
    );
    while no_flag_content.len() < 6 * 1024 {
        no_flag_content.push_str("Usage instructions and examples without dashed options.\n");
    }
    fs::write(&no_flag_path, &no_flag_content).unwrap();

    let with_flag_content = format!(
        "---\nname: complex-planner\ncategory: workflow\ndescription: Multi-stage planner supporting mutually exclusive modes\nargument-hint: \"[--fast|--hard] [--mode a|b]\"\n---\n\n{}",
        build_synthetic_flag_body(12)
    );
    fs::write(&with_flag_path, &with_flag_content).unwrap();

    let mut group = c.benchmark_group("parse_skill_file");
    group.bench_function("no_flags_6kb", |b| {
        b.iter(|| parse_skill_file(black_box(&no_flag_path), black_box("Custom")))
    });
    group.bench_function("with_flags_12kb", |b| {
        b.iter(|| parse_skill_file(black_box(&with_flag_path), black_box("Custom")))
    });
    group.finish();

    let _ = fs::remove_dir_all(&dir);
}

fn bench_scan_and_rebuild(c: &mut Criterion) {
    let dir = make_temp_dir("scan500");
    let skills_root = dir.join("skills");
    fs::create_dir_all(&skills_root).unwrap();

    let plain_body = "Detailed markdown instructions without flags.\n".repeat(90);
    let flag_body = "| Flag | Purpose |\n|---|---|\n| `--fast` | Fast execution |\n| `--strict` | Strict check |\n\n"
        .to_string()
        + &"More documentation lines.\n".repeat(60);

    for i in 0..500usize {
        let sk_dir = skills_root.join(format!("skill-{i:04}"));
        fs::create_dir_all(&sk_dir).unwrap();
        let content = if i % 20 == 0 {
            format!(
                "---\nname: skill-{i:04}\ncategory: workflow\ndescription: Skill {i} with flags\nargument-hint: \"[--fast|--strict]\"\n---\n\n{flag_body}"
            )
        } else {
            format!(
                "---\nname: skill-{i:04}\ncategory: engineering\ndescription: Standard skill {i} documentation\n---\n\n{plain_body}"
            )
        };
        fs::write(sk_dir.join("SKILL.md"), content).unwrap();
    }

    let cfg = AppConfig {
        extra_skill_dirs: vec![skills_root.to_string_lossy().to_string()],
        ..AppConfig::default()
    };

    c.bench_function("scan_and_rebuild_500_skills", |b| {
        b.iter(|| {
            let scanned = scan_global_sources_only(black_box(&cfg));
            let mut idx = SkillIndex::new(cfg.clone());
            black_box(idx.apply_global_scanned(scanned));
        })
    });

    let _ = fs::remove_dir_all(&dir);
}

fn bench_fuzzy_2000(c: &mut Criterion) {
    let ascii_names: Vec<String> = (0..2000)
        .map(|i| match i % 4 {
            0 => format!("code-review-service-{i:04}"),
            1 => format!("project-plan-runner-{i:04}"),
            2 => format!("git-create-branch-{i:04}"),
            _ => format!("database-query-audit-{i:04}"),
        })
        .collect();

    let vi_names: Vec<String> = (0..2000)
        .map(|i| match i % 3 {
            0 => format!("Điều-phối-tác-vụ-{i:04}"),
            1 => format!("Kiểm-tra-mã-nguồn-{i:04}"),
            _ => format!("Thiết-kế-giao-diện-{i:04}"),
        })
        .collect();

    let mut group = c.benchmark_group("fuzzy_score_2000");
    group.bench_function("ascii_cr", |b| {
        b.iter(|| {
            let mut hits = 0usize;
            for name in &ascii_names {
                if fuzzy_score(black_box("cr"), black_box(name)).is_some() {
                    hits += 1;
                }
            }
            hits
        })
    });
    group.bench_function("vietnamese_dieu", |b| {
        b.iter(|| {
            let mut hits = 0usize;
            for name in &vi_names {
                if fuzzy_score(black_box("điều"), black_box(name)).is_some() {
                    hits += 1;
                }
            }
            hits
        })
    });
    group.finish();
}

fn bench_vi_map_and_state_2000(c: &mut Criterion) {
    let map = ViLocaleMap::default();
    let mut state = StateStore::default();
    let names: Vec<String> = (0..2000).map(|i| format!("skill-{i:04}")).collect();
    for (i, n) in names.iter().enumerate() {
        if i % 3 == 0 {
            state.record_use(n, 1_700_000_000 + i as u64);
        }
        if i % 25 == 0 {
            state.toggle_pin(n);
        }
    }

    c.bench_function("vi_map_and_state_lookup_2000", |b| {
        b.iter(|| {
            let mut total = 0i64;
            for name in &names {
                let desc = map.skill_description(name, "Analyze workspace code and generate summary", true);
                let cat = map.translate_category("engineering");
                let (pin, frec) = state.usage_summary(name, 1_700_002_500);
                total += desc.len() as i64 + cat.len() as i64 + frec + i64::from(pin);
            }
            total
        })
    });
}

criterion_group!(
    benches,
    bench_parse_skill_file,
    bench_scan_and_rebuild,
    bench_fuzzy_2000,
    bench_vi_map_and_state_2000
);
criterion_main!(benches);
