//! Golden test: load `data/samples/simple_locator.ma` and verify the scene.

use std::fs;
use std::path::Path;

use yamel::interpreter::execute;
use yamel::lexer::lex;
use yamel::parser::parse;
use yamel::scene::{AttrValue, Scene};

fn sample_path() -> &'static Path {
    // ink2mini/tests/ -> repository root/data/samples/simple_locator.ma
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/samples/simple_locator.ma");
    // Leak is fine for tests; keeps the signature simple.
    Box::leak(Box::new(root.canonicalize().unwrap()))
}

#[test]
fn loads_simple_locator() {
    let text = fs::read_to_string(sample_path()).expect("sample file should be readable");

    let tokens = lex(&text).expect("lexing the sample file should succeed");
    let statements = parse(tokens).expect("parsing the sample file should succeed");

    let mut scene = Scene::new();
    for stmt in &statements {
        let result = execute(&mut scene, stmt);
        assert!(
            result.is_ok(),
            "statement on line {} should succeed: {:?}",
            stmt.line,
            result.err()
        );
    }

    // Units (from currentUnit)
    assert_eq!(scene.units.linear.as_deref(), Some("centimeter"));
    assert_eq!(scene.units.angular.as_deref(), Some("degree"));
    assert_eq!(scene.units.time.as_deref(), Some("film"));

    // Requirements (from requires)
    assert!(scene.requires.contains(&("maya".to_string(), "2025".to_string())));

    // Nodes
    let locator = scene.find_by_name("locator1").expect("locator1 should exist");
    let shape = scene.find_by_name("locatorShape1").expect("locatorShape1 should exist");
    assert_eq!(scene.nodes[locator].node_type, "transform");
    assert_eq!(scene.nodes[shape].node_type, "locator");

    // UUIDs from rename -uid
    assert_eq!(
        scene.nodes[locator].uid.as_deref(),
        Some("11111111-1111-1111-1111-111111111111")
    );
    assert_eq!(
        scene.nodes[shape].uid.as_deref(),
        Some("22222222-2222-2222-2222-222222222222")
    );

    // Parenting (from createNode -p)
    assert_eq!(
        scene.nodes[shape].parent.as_deref(),
        Some("locator1")
    );

    // Translation (from setAttr ".t" -type "double3" 0 5 0)
    assert_eq!(
        scene.nodes[locator].attributes.get(".t"),
        Some(&AttrValue::Vec3([0.0, 5.0, 0.0]))
    );

    // Visibility keyability (from setAttr -k off ".v" on the shape)
    assert_eq!(
        scene.nodes[shape].keyable.get(".v"),
        Some(&false)
    );
}
