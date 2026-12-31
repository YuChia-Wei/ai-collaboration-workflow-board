use external_sources::source_observation::sprints::{
    Item, Selection, Template, normalize, templates,
};

fn story(kind: &str) -> Item {
    Item {
        id: 73,
        revision: 8,
        kind: kind.into(),
        title: "寄出通知".into(),
        state: "New".into(),
        area: "團隊\\通知".into(),
        iteration: "團隊\\一期".into(),
        assigned_to: "陳小美".into(),
        assigned_name: String::new(),
        tags: String::new(),
        parent: None,
    }
}

fn example() -> Template {
    templates(include_str!(
        "../../../../BC-Contracts/Sprints/templates.json"
    ))
    .unwrap()
    .remove(0)
}

#[test]
fn both_kinds_use_the_team_sprint_and_inherit_identity_and_area() {
    for kind in ["Bug", "User Story"] {
        let parent = story(kind);
        let rows = example()
            .expand(&parent, Some("團隊\\二期"), &Selection::default())
            .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "[BE] 開發");
        assert_eq!(rows[1].title, "[BE] 測試");
        for row in rows {
            assert_eq!(row.tags, "BE");
            assert_eq!(row.assigned_to, "陳小美");
            assert_eq!(row.area, "團隊\\通知");
            assert_eq!(row.iteration, "團隊\\二期");
        }
    }
    assert!(
        example()
            .expand(&story("Task"), None, &Selection::default())
            .is_err()
    );
}

#[test]
fn overrides_take_precedence_and_a_missing_current_iteration_falls_back_to_the_parent() {
    let mut template = example();
    template.tasks[1].title = "驗證 {id} {title}".into();
    template.tasks[1].tags = " BE;QA;be;; ".into();
    template.tasks[1].assigned_to = Some("alice".into());
    let only = Selection {
        only: Some(vec!["test".into()]),
        area: Some("團隊".into()),
        assigned_to: Some("bob".into()),
        ..Default::default()
    };
    let rows = template.expand(&story("Bug"), None, &only).unwrap();
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.title, "驗證 73 寄出通知");
    assert_eq!(row.assigned_to, "bob");
    assert_eq!(row.tags, "BE; QA");
    assert_eq!(row.iteration, "團隊\\一期");
    assert_eq!(row.area, "團隊");
}

#[test]
fn reject_surprises_in_templates_selections_and_edited_rows() {
    let parent = story("Bug");
    for key in [
        vec![],
        vec!["missing".into()],
        vec!["test".into(), "test".into()],
    ] {
        let select = Selection {
            only: Some(key),
            ..Default::default()
        };
        assert!(example().expand(&parent, None, &select).is_err());
    }
    assert!(templates("[]").is_err());
    let mut template = example();
    template.tasks[0].remaining_work = Some(-1.);
    assert!(templates(&serde_json::to_string(&[template]).unwrap()).is_err());
    let mut rows = example()
        .expand(&parent, None, &Selection::default())
        .unwrap();
    rows[0].title = " [be] 測試 ".into();
    assert!(normalize(rows.clone()).is_err());
    rows[0].title = "工作\n說明".into();
    assert!(normalize(rows.clone()).is_err());
    rows[0].title = "x".repeat(256);
    assert!(normalize(rows).is_err());
}
