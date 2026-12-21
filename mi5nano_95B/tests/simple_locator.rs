use std::path::PathBuf;

use yamel::{execute, lex, load_source, parse, run_input, Scene, Terminal};

fn sample(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repository root")
        .join("data/samples")
        .join(name)
}

fn sample_source(name: &str) -> String {
    std::fs::read_to_string(sample(name)).unwrap_or_else(|error| {
        panic!("could not read sample {name}: {error}");
    })
}

#[test]
fn simple_locator_parses_and_runs() {
    let source = sample_source("simple_locator.ma");
    let tokens = lex(&source).expect("sample should lex");
    let statements = parse(&tokens).expect("sample should parse");
    assert_eq!(statements.len(), 8);
    assert_eq!(
        statements
            .iter()
            .map(|statement| statement.keyword.as_str())
            .collect::<Vec<_>>(),
        [
            "requires",
            "currentUnit",
            "createNode",
            "rename",
            "setAttr",
            "createNode",
            "rename",
            "setAttr"
        ]
    );

    let mut scene = Scene::new();
    let report = load_source(&mut scene, &source).expect("sample should load");
    assert!(report.is_clean(), "errors: {:?}", report.errors);
    assert_eq!(report.executed, 8);
    assert_eq!(
        scene.requires,
        vec![("maya".to_string(), "2025".to_string())]
    );
    assert_eq!(scene.units.linear.as_deref(), Some("centimeter"));
    assert_eq!(scene.units.angular.as_deref(), Some("degree"));
    assert_eq!(scene.units.time.as_deref(), Some("film"));

    assert_eq!(scene.nodes.len(), 2);
    let locator = scene.get("locator1").expect("locator1 node");
    assert_eq!(locator.node_type, "transform");
    assert_eq!(
        locator.uid.as_deref(),
        Some("11111111-1111-1111-1111-111111111111")
    );
    assert_eq!(locator.attribute(".t").unwrap().display(), "0 5 0");

    let shape = scene.get("locatorShape1").expect("locatorShape1 node");
    assert_eq!(shape.node_type, "locator");
    assert_eq!(shape.parent.as_deref(), Some("locator1"));
    assert_eq!(
        shape.uid.as_deref(),
        Some("22222222-2222-2222-2222-222222222222")
    );
    assert_eq!(shape.is_keyable(".v"), Some(false));
    assert_eq!(scene.selection, vec!["locatorShape1".to_string()]);
}

#[test]
fn terminal_executes_sample_commands() {
    let mut scene = Scene::new();
    let created = run_input(&mut scene, "createNode transform -n \"locator1\";").unwrap();
    assert!(created.contains("locator1"));
    let renamed = run_input(&mut scene, "rename -uid \"abc\";").unwrap();
    assert!(renamed.contains("abc"));
    let translated = run_input(&mut scene, "setAttr \".t\" -type \"double3\" 0 5 0;").unwrap();
    assert_eq!(translated, "locator1.t = 0 5 0");
    run_input(&mut scene, "setAttr -k off \".v\";").unwrap();
    assert_eq!(scene.get("locator1").unwrap().is_keyable("v"), Some(false));
}

#[test]
fn terminal_facade_loads_the_sample() {
    let mut terminal = Terminal::new();
    let mut output = Vec::new();
    let errors = terminal
        .load_file(sample("simple_locator.ma"), &mut output)
        .expect("sample should load through Terminal");
    assert_eq!(errors, 0);
    assert_eq!(terminal.scene.nodes.len(), 2);
    assert!(String::from_utf8(output)
        .unwrap()
        .contains("8 statement(s) executed"));
}

#[test]
fn other_simple_samples_load_without_errors() {
    for name in ["simple_shpere.ma", "simple_nurb_shpere.ma"] {
        let mut scene = Scene::new();
        let report = load_source(&mut scene, &sample_source(name)).unwrap();
        assert!(report.is_clean(), "{name}: {:?}", report.errors);
        assert!(!scene.nodes.is_empty(), "{name}");
    }
}

#[test]
fn execute_api_is_available_for_individual_statements() {
    let mut scene = Scene::new();
    let statements = parse(lex("createNode transform -n \"node\";").unwrap()).unwrap();
    execute(&mut scene, &statements[0]).unwrap();
    assert!(scene.get("node").is_some());
}
