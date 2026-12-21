//! Integration test: parse and execute the documented sample
//! `data/samples/simple_locator.ma` and check the resulting scene.

use std::path::Path;

use yamel::lexer::lex;
use yamel::parser::parse;
use yamel::scene::{AttrValue, Scene};
use yamel::{execute, Terminal};

fn sample_path() -> std::path::PathBuf {
    // tests/ -> qwen4_35B/ -> yama/
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("data")
        .join("samples")
        .join("simple_locator.ma")
}

#[test]
fn parses_and_runs_simple_locator() {
    let path = sample_path();
    assert!(path.exists(), "sample file missing: {}", path.display());

    let content = std::fs::read_to_string(&path).unwrap();
    let tokens = lex(&content).unwrap();
    let statements = parse(tokens).unwrap();

    // requires maya "2025";
    // currentUnit -l centimeter -a degree -t film;
    // createNode transform -n "locator1";
    //   rename -uid "...";
    //   setAttr ".t" -type "double3" 0 5 0;
    // createNode locator -n "locatorShape1" -p "locator1";
    //   rename -uid "...";
    //   setAttr -k off ".v";
    assert_eq!(statements.len(), 8, "expected 8 statements");

    let mut scene = Scene::new();
    let mut errors = 0;
    for stmt in &statements {
        if let Err(e) = execute(&mut scene, stmt) {
            errors += 1;
            eprintln!("exec error at line {}: {}", stmt.line, e);
        }
    }
    assert_eq!(errors, 0, "no statement should fail");

    // requires recorded
    assert_eq!(scene.requires.len(), 1);
    assert_eq!(scene.requires[0], ("maya".into(), "2025".into()));

    // units recorded
    assert_eq!(scene.units.linear.as_deref(), Some("centimeter"));
    assert_eq!(scene.units.angular.as_deref(), Some("degree"));
    assert_eq!(scene.units.time.as_deref(), Some("film"));

    // two nodes created
    assert_eq!(scene.nodes.len(), 2);

    let locator1 = scene.find_by_name("locator1").expect("locator1");
    assert_eq!(scene.nodes[locator1].node_type, "transform");
    assert_eq!(
        scene.nodes[locator1].uid.as_deref(),
        Some("11111111-1111-1111-1111-111111111111")
    );
    assert_eq!(
        scene.nodes[locator1].attributes[0],
        (".t".into(), AttrValue::Vec3([0.0, 5.0, 0.0]))
    );

    let shape1 = scene.find_by_name("locatorShape1").expect("locatorShape1");
    assert_eq!(scene.nodes[shape1].node_type, "locator");
    assert_eq!(scene.nodes[shape1].parent.as_deref(), Some("locator1"));
    assert_eq!(
        scene.nodes[shape1].uid.as_deref(),
        Some("22222222-2222-2222-2222-222222222222")
    );
    assert_eq!(
        scene.nodes[shape1].keyable[0],
        (".v".into(), false)
    );

    // The last createNode selects the shape node.
    assert_eq!(scene.selection, vec![scene.nodes[shape1].id]);
}

#[test]
fn terminal_loads_sample_without_errors() {
    let mut term = Terminal::new();
    let mut sink = Vec::new();
    let errors = term.load_file(&sample_path(), &mut sink).unwrap();
    assert_eq!(errors, 0);
    assert_eq!(term.scene.nodes.len(), 2);
}

#[test]
fn eval_single_statement() {
    let mut term = Terminal::new();
    let note = term.eval("createNode transform -n \"loc\";").unwrap();
    assert!(note.contains("loc"), "note was: {}", note);
    assert_eq!(term.scene.nodes.len(), 1);

    let note = term.eval("setAttr \".t\" -type \"double3\" 1 2 3;").unwrap();
    assert!(note.contains("1 2 3"), "note was: {}", note);
}