use yamel::{execute, load_source, parser::parse, lexer::lex, Scene};
use std::path::PathBuf;

fn sample(name: &str) -> String {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.pop(); // repo root (muse15_30B is a sibling of data/)
    let src = std::fs::read_to_string(p.join("data/samples").join(name))
        .unwrap_or_else(|_| panic!("sample {name} not found"));
    src
}

#[test]
fn simple_locator_parses_and_runs() {
    let src = sample("simple_locator.ma");
    let stmts = parse(&lex(&src).unwrap()).unwrap();
    assert_eq!(stmts.iter().map(|s| s.keyword.as_str()).collect::<Vec<_>>(),
               ["requires", "currentUnit", "createNode", "rename", "setAttr",
                "createNode", "rename", "setAttr"]);

    let mut scene = Scene::new();
    let report = load_source(&mut scene, &src).unwrap();
    assert!(report.is_clean(), "errors: {:?}", report.errors);
    assert_eq!(report.executed, 8);
    assert_eq!(scene.requires, vec![("maya".to_string(), "2025".to_string())]);
    assert_eq!(scene.units.linear.as_deref(), Some("centimeter"));
    assert_eq!(scene.units.angular.as_deref(), Some("degree"));
    assert_eq!(scene.units.time.as_deref(), Some("film"));

    assert_eq!(scene.nodes.len(), 2);
    let locator = scene.get("locator1").expect("locator1");
    assert_eq!(locator.node_type, "transform");
    assert_eq!(locator.uid.as_deref(), Some("11111111-1111-1111-1111-111111111111"));
    assert_eq!(locator.attrs["t"].display(), "0 5 0");

    let shape = scene.get("locatorShape1").expect("locatorShape1");
    assert_eq!(shape.node_type, "locator");
    assert_eq!(shape.parent.as_deref(), Some("locator1"));
    assert_eq!(shape.uid.as_deref(), Some("22222222-2222-2222-2222-222222222222"));
    assert!(shape.keyable.get("v") == Some(&false));
    assert_eq!(scene.selection, vec!["locatorShape1".to_string()]);
}

#[test]
fn interactive_statements_from_sample() {
    let mut scene = Scene::new();
    let run = |scene: &mut Scene, s: &str| {
        let stmts = parse(&lex(s).unwrap()).unwrap();
        execute(scene, &stmts[0]).unwrap()
    };
    assert!(run(&mut scene, "createNode transform -n \"locator1\";").contains("locator1"));
    assert_eq!(run(&mut scene, "rename -uid \"abc\";"), "uid abc set on 1 node(s): locator1");
    assert_eq!(run(&mut scene, "setAttr \".t\" -type \"double3\" 0 5 0;"), "locator1.t = 0 5 0");
    assert_eq!(run(&mut scene, "setAttr -k off \".v\";"), "locator1.v = (unset)");
}

#[test]
fn other_simple_samples_load_without_errors() {
    for name in ["simple_shpere.ma", "simple_nurb_shpere.ma"] {
        let mut scene = Scene::new();
        let report = load_source(&mut scene, &sample(name)).unwrap();
        assert!(report.is_clean(), "{name}: {:?}", report.errors);
        assert!(!scene.nodes.is_empty(), "{name}");
    }
}

#[test]
fn set_attr_subvalue_and_add_attr_flags() {
    let mut scene = Scene::new();
    let run = |scene: &mut Scene, s: &str| {
        let stmts = parse(&lex(s).unwrap()).unwrap();
        execute(scene, &stmts[0]).unwrap()
    };
    run(&mut scene, "createNode mesh -n \"polySurface1\";");
    assert_eq!(run(&mut scene, "setAttr -s 4 \".iog[0].og\";"), "polySurface1.iog[0].og = (unset)");
    // `-m` must not swallow the following `-sn` flag.
    assert!(run(&mut scene, "addAttr -ci true -m -sn \"stringOptions\" -nc 3;").contains("stringOptions"));
    assert_eq!(scene.get("polySurface1").unwrap().dynamic_attrs, vec!["stringOptions".to_string()]);
}

#[test]
fn select_ne_global_node_materialises_placeholder() {
    let mut scene = Scene::new();
    let report = load_source(&mut scene, "//Maya ASCII 2025 scene\nselect -ne :time1;\nsetAttr \".o\" 1;").unwrap();
    assert!(report.is_clean(), "errors: {:?}", report.errors);
    assert_eq!(scene.get("time1").unwrap().attrs["o"].display(), "1");
}

#[test]
fn unknown_command_is_skipped_not_fatal() {
    let mut scene = Scene::new();
    let report = load_source(&mut scene, "//Maya ASCII 2025 scene\npolyFaces 1 2 3;\ncreateNode transform -n \"t1\";").unwrap();
    assert!(report.is_clean());
    assert_eq!(report.skipped.len(), 1);
    assert_eq!(scene.nodes.len(), 1);
}
