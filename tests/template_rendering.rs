use std::collections::BTreeMap;

use open_ralph_wiggum_rust::prompt::template::render_template;

#[test]
fn replaces_known_template_tokens() {
    let template = "Iteration {{iteration}}: {{prompt}}";
    let values = BTreeMap::from([
        ("iteration", "3".to_string()),
        ("prompt", "port the status command".to_string()),
    ]);

    let rendered = render_template(template, &values);
    assert_eq!(rendered, "Iteration 3: port the status command");
}

#[test]
fn leaves_unknown_tokens_untouched() {
    let template = "{{prompt}} / {{missing}}";
    let values = BTreeMap::from([("prompt", "task".to_string())]);

    let rendered = render_template(template, &values);
    assert_eq!(rendered, "task / {{missing}}");
}
