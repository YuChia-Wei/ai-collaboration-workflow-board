use crate::{
    azure::{Azure, Endpoint, Transport},
    *,
};
use serde_json::{Value, json};
use std::{cell::RefCell, collections::VecDeque, rc::Rc};
use tempfile::{TempDir, tempdir};

#[derive(Default, Clone)]
struct Script(Rc<RefCell<Exchange>>);
#[derive(Default)]
struct Exchange {
    replies: VecDeque<Result<(u16, Value)>>,
    calls: Vec<(String, Option<Value>, bool)>,
}
impl Script {
    fn push(&self, code: u16, value: Value) {
        self.0.borrow_mut().replies.push_back(Ok((code, value)))
    }
    fn answer(&self, value: Value) {
        self.push(200, value)
    }
    fn remaining(&self) -> usize {
        self.0.borrow().replies.len()
    }
}
impl Transport for Script {
    fn exchange(&mut self, path: &str, body: Option<&[u8]>, patch: bool) -> Result<(u16, Vec<u8>)> {
        let mut data = self.0.borrow_mut();
        data.calls.push((
            path.into(),
            body.map(|bytes| serde_json::from_slice(bytes).unwrap()),
            patch,
        ));
        let (code, reply) = data.replies.pop_front().expect("unexpected request")?;
        Ok((code, serde_json::to_vec(&reply)?))
    }
}

fn server(mode: Mode) -> Settings {
    Settings {
        mode,
        collection: "https://board.example.test:8443/tfs/v2/Default%20Collection/".into(),
        project: "Test Project".into(),
        team: "Team 1".into(),
        version: "7.0".into(),
        saved: false,
    }
}

fn given(mode: Mode) -> (TempDir, Client, Script) {
    let dir = tempdir().unwrap();
    let profile = Profile::open(Some(dir.path().into())).unwrap();
    let settings = server(mode);
    profile.write("azure.json", &settings).unwrap();
    let mut connection = profile.connection().unwrap();
    connection.diagnostics(true);
    let script = Script::default();
    let source = Box::new(Azure {
        connection: connection.clone(),
        endpoint: Endpoint::new(&settings).unwrap(),
        transport: script.clone(),
    });
    let client = Client {
        connection,
        source,
        scope: settings.scope().unwrap(),
    };
    (dir, client, script)
}

const SPRINT: &str = "22222222-2222-2222-2222-222222222224";
fn item(id: u32, kind: &str, title: &str) -> Value {
    json!({"id":id,"rev":3,"fields":{
        "System.TeamProject":"Test Project","System.WorkItemType":kind,
        "System.Title":title,"System.State":"Active","System.AssignedTo":{"uniqueName":"private@example.test"},
        "System.IterationPath":"Test Project\\old","System.AreaPath":"Test Project\\Area"
    }})
}
fn story() -> Value {
    item(17, "User Story", "private title")
}
fn draft() -> Draft {
    let parent = Item {
        id: 17,
        revision: 3,
        kind: "User Story".into(),
        title: "private title".into(),
        state: "Active".into(),
        assigned_to: "private@example.test".into(),
        iteration: r"Test Project\old".into(),
        area: r"Test Project\Area".into(),
        tags: String::new(),
        parent: None,
    };
    let mut fields = templates(DEFAULT_TEMPLATES).unwrap()[0]
        .expand(
            &parent,
            Some("Test Project\\current"),
            &Selection::default(),
        )
        .unwrap();
    fields[0].remaining_work = Some(2.5);
    fields[0].activity = Some("Development".into());
    fields[0].description = Some("<x>\r\n&".into());
    Draft::Edited {
        parent_revision: 3,
        fields,
    }
}
fn validate() -> Value {
    json!({"fields":{"System.WorkItemType":"Task"}})
}

#[test]
fn reject_credentials_downgrades_path_confusion_and_bad_identifiers() {
    let mut cfg = server(Mode::ReadOnly);
    for bad in [
        "http://dev/tfs/collection",
        "https://user:pass@dev/tfs",
        "https://dev/../other",
        "https://dev/a/%2e%2e",
        "https://dev/%2fother",
        "https://dev/tfs?x=y",
        "https://dev/collection#hash",
        "https://dev/a\\b",
        "https://dev/collection/_apis",
        "https://dev",
        "https://dev/%255cother",
        "https://dev//path",
    ] {
        cfg.collection = bad.into();
        assert!(Endpoint::new(&cfg).is_err(), "{bad}");
    }
    cfg = server(Mode::Write);
    cfg.team = "../Project".into();
    assert!(Endpoint::new(&cfg).is_err());
    cfg = server(Mode::Write);
    cfg.version = "2.0".into();
    assert!(Endpoint::new(&cfg).is_err());
    assert!(profile::check_secret("bad\r\nsecret").is_err());
}

#[test]
fn team_paths_and_current_sprint_are_resolved_before_batched_parentage() {
    let (_dir, mut client, net) = given(Mode::ReadOnly);
    net.answer(json!({"values":[{"id":SPRINT,"name":"Mar"}]}));
    net.answer(json!({"value":[{"id":SPRINT}]}));
    net.answer(json!({"id":SPRINT,"path":"Test Project\\FY\\Mar"}));
    net.answer(
        json!({"workItemRelations":[{"source":null,"target":{"id":17}},
        {"source":{"id":17},"target":{"id":18},"rel":"System.LinkTypes.Hierarchy-Forward"}]}),
    );
    net.answer(json!({"value":[item(18,"Task","demo"),story()]}));
    let (board, _) = client.board(None).unwrap();
    assert_eq!(board.sprint.path, r"Test Project\FY\Mar");
    assert_eq!(board.items[1].parent, Some(17));
    let data = net.0.borrow();
    let root = "/tfs/v2/Default%20Collection/Test%20Project";
    let iterations = format!("{root}/Team%201/_apis/work/teamsettings/iterations");
    assert_eq!(data.calls[0].0, format!("{iterations}?api-version=7.0"));
    assert_eq!(
        data.calls[1].0,
        format!("{iterations}?$timeframe=current&api-version=7.0")
    );
    assert_eq!(
        data.calls[3].0,
        format!("{iterations}/{SPRINT}/workitems?api-version=7.0")
    );
    assert_eq!(
        data.calls[4].0,
        format!("{root}/_apis/wit/workitemsbatch?api-version=7.0")
    );
    assert_eq!(data.calls[4].1.as_ref().unwrap()["ids"], json!([17, 18]));
    assert!(!data.calls[4].2);
}

#[test]
fn child_ids_only_are_followed_in_groups_of_two_hundred_and_incomplete_batches_stop_the_plan() {
    let (_dir, mut client, net) = given(Mode::Write);
    let mut parent = story();
    let links:Vec<_>=(100..=300).map(|id| json!({"rel":"System.LinkTypes.Hierarchy-Forward","url":format!("https://other.invalid/path/{id}")})).collect();
    parent["relations"] = json!(links);
    let first: Vec<_> = (100..300).map(|id| item(id, "Task", "different")).collect();
    for complete in [false, true] {
        net.answer(parent.clone());
        net.answer(json!({"value":first}));
        let mut task = item(300, "Task", " [be] 開發 ");
        task["fields"]["System.State"] = json!("Closed");
        net.answer(if complete {
            json!({"value":[task]})
        } else {
            json!({"value":[]})
        });
        let plan = client.preview(17, &draft());
        if !complete {
            assert!(plan.is_err());
            continue;
        }
        assert_eq!(plan.unwrap().tasks[0].existing_id, Some(300));
    }
    let data = net.0.borrow();
    assert!(
        data.calls
            .iter()
            .all(|(path, _, _)| path.starts_with("/tfs/v2/"))
    );
    assert_eq!(
        data.calls[1].1.as_ref().unwrap()["ids"]
            .as_array()
            .unwrap()
            .len(),
        200
    );
    assert_eq!(data.calls[2].1.as_ref().unwrap()["ids"], json!([300]));
}

#[test]
fn validate_all_then_recheck_before_patch_and_never_retry_an_ambiguous_post() {
    let (dir, mut client, net) = given(Mode::Write);
    net.answer(story());
    let plan = client.preview(17, &draft()).unwrap();
    net.answer(story());
    net.answer(validate());
    net.answer(validate());
    net.answer(story());
    net.answer(json!({"id":501}));
    net.push(503, json!({"message":"secret server response"}));
    let results = client.apply(17, &draft(), &plan.confirmation).unwrap();
    assert_eq!(results[0].status, Status::Created);
    assert_eq!(results[0].id, Some(501));
    assert_eq!(results[1].status, Status::Unknown);
    assert_eq!(net.remaining(), 0);
    {
        let data = net.0.borrow();
        let calls = &data.calls;
        assert_eq!(calls.len(), 7);
        assert!(
            calls[0]
                .0
                .ends_with("/17?$expand=Relations&api-version=7.0")
        );
        assert!(
            calls[2]
                .0
                .ends_with("/$Task?validateOnly=true&api-version=7.0")
        );
        assert_eq!(calls[2].1, calls[5].1);
        assert!(calls[5].2 && calls[5].0.ends_with("/$Task?api-version=7.0"));
        let patch = calls[5].1.as_ref().unwrap().as_array().unwrap();
        for (field, value) in [
            ("System.Title", json!("[BE] 開發")),
            ("System.AssignedTo", json!("private@example.test")),
            ("System.AreaPath", json!("Test Project\\Area")),
            ("System.IterationPath", json!("Test Project\\current")),
            ("System.Tags", json!("BE")),
            ("Microsoft.VSTS.Scheduling.RemainingWork", json!(2.5)),
            ("Microsoft.VSTS.Common.Activity", json!("Development")),
            ("System.Description", json!("&lt;x&gt;<br>&amp;")),
        ] {
            assert!(
                patch
                    .contains(&json!({"op":"add","path":format!("/fields/{field}"),"value":value}))
            );
        }
        assert_eq!(
            patch.last().unwrap(),
            &json!({"op":"add","path":"/relations/-","value":{
            "rel":"System.LinkTypes.Hierarchy-Reverse",
            "url":"https://board.example.test:8443/tfs/v2/Default%20Collection/_apis/wit/workItems/17"}})
        );
    }
    net.answer(story());
    let review = client.preview(17, &draft()).unwrap();
    assert!(review.tasks[1].needs_review);
    net.answer(story());
    assert!(
        client
            .apply(17, &draft(), &review.confirmation)
            .unwrap_err()
            .uncertain
    );
    net.answer(story());
    client.confirm_absent(&review, "test").unwrap();
    net.answer(story());
    assert!(!client.preview(17, &draft()).unwrap().tasks[1].needs_review);
    let log = std::fs::read_to_string(dir.path().join("sprint.log")).unwrap();
    assert!(log.contains("op=AzureCreate http=503"));
    for private in [
        "private",
        "secret",
        "example.test",
        "/tfs/",
        "開發",
        "Test Project",
        "Authorization",
    ] {
        assert!(!log.contains(private))
    }
}

#[test]
fn readonly_validation_failure_and_changed_revision_never_reach_creation() {
    for mode in [Mode::ReadOnly, Mode::Write] {
        let (_dir, mut client, net) = given(mode);
        net.answer(story());
        let plan = client.preview(17, &draft()).unwrap();
        if mode == Mode::Write {
            net.answer(story());
            net.answer(validate());
            net.push(400, json!({}));
            assert_eq!(
                client
                    .apply(17, &draft(), &plan.confirmation)
                    .unwrap_err()
                    .http,
                Some(400)
            );
            net.answer(story());
            net.answer(validate());
            net.answer(validate());
            let mut changed = story();
            changed["rev"] = json!(4);
            net.answer(changed);
        }
        assert!(client.apply(17, &draft(), &plan.confirmation).is_err());
        assert_eq!(net.remaining(), 0);
        assert!(
            net.0
                .borrow()
                .calls
                .iter()
                .all(|(p, _, patch)| !patch || p.contains("validateOnly=true"))
        );
    }
}

#[test]
fn a_send_timeout_is_not_retried_and_only_the_windows_code_reaches_diagnostics() {
    let (dir, mut client, net) = given(Mode::Write);
    net.answer(story());
    let plan = client.preview(17, &draft()).unwrap();
    net.answer(story());
    net.answer(validate());
    net.answer(validate());
    net.answer(story());
    net.0.borrow_mut().replies.push_back(Err(Fault {
        win32: Some(12002),
        ..Fault::from("mock timeout detail")
    }));
    let results = client.apply(17, &draft(), &plan.confirmation).unwrap();
    assert_eq!(results[0].status, Status::Unknown);
    assert_eq!(results[1].status, Status::NotSent);
    assert_eq!(net.0.borrow().calls.len(), 6);
    let log = std::fs::read_to_string(dir.path().join("sprint.log")).unwrap();
    assert!(log.contains("op=AzureCreate http=0 win32=12002"));
    assert!(!log.contains("mock timeout detail"));
    net.answer(story());
    let next = client.preview(17, &draft()).unwrap();
    assert!(next.tasks[0].needs_review);
    assert!(!next.tasks[1].needs_review);
}

#[test]
fn a_missing_id_requires_review_and_blocks_the_rest_even_after_reopen() {
    let (_dir, mut client, net) = given(Mode::Write);
    net.answer(story());
    let plan = client.preview(17, &draft()).unwrap();
    net.answer(story());
    net.answer(validate());
    net.answer(validate());
    net.answer(story());
    net.answer(json!({}));
    let results = client.apply(17, &draft(), &plan.confirmation).unwrap();
    assert_eq!(results[0].status, Status::Unknown);
    assert_eq!(results[1].status, Status::NotSent);
    let mut reopened = Client {
        connection: client.connection.profile.connection().unwrap(),
        ..client
    };
    net.answer(story());
    assert!(reopened.preview(17, &draft()).unwrap().tasks[0].needs_review);
}

#[test]
fn cross_project_items_redirects_and_stale_configuration_are_rejected() {
    let (_dir, mut client, net) = given(Mode::Write);
    let mut item = story();
    item["fields"]["System.TeamProject"] = json!("Other");
    net.answer(item);
    assert!(client.parent(17).is_err());
    net.push(302, json!({"url":"https://other.invalid"}));
    assert_eq!(client.parent(17).unwrap_err().http, Some(302));
    client
        .connection
        .profile
        .write("azure.json", &server(Mode::ReadOnly))
        .unwrap();
    assert!(client.parent(17).is_err());
    assert_eq!(net.0.borrow().calls.len(), 2);
}

#[test]
fn competing_writers_and_template_replacements_fail_before_any_change() {
    let dir = tempdir().unwrap();
    let profile = Profile::open(Some(dir.path().into())).unwrap();
    let mut client = profile.connection().unwrap().open().unwrap();
    let request = Draft::Template {
        id: "be".into(),
        selection: Selection::default(),
    };
    let preview = client.preview(102, &request).unwrap();
    let lock = profile.acquire().unwrap();
    assert!(client.apply(102, &request, &preview.confirmation).is_err());
    drop(lock);
    let old = profile.template_text().unwrap();
    let edited = old.replace("[BE] 測試", "[BE] {id} 驗證");
    profile.save_templates(&edited, &old).unwrap();
    assert!(profile.save_templates(&old, &old).is_err());
    assert!(client.apply(102, &request, &preview.confirmation).is_err());
    assert!(client.parent(102).unwrap().children.is_empty());
    assert_eq!(
        client.preview(102, &request).unwrap().tasks[1].fields.title,
        "[BE] 102 驗證"
    );
}

#[test]
fn logging_is_opt_in_rotates_and_never_captures_a_project_title() {
    let dir = tempdir().unwrap();
    let profile = Profile::open(Some(dir.path().into())).unwrap();
    let mut connection = profile.connection().unwrap();
    connection.open().unwrap().parent(101).unwrap();
    let path = dir.path().join("sprint.log");
    assert!(!path.exists());
    std::fs::write(&path, vec![b'x'; 256 * 1024]).unwrap();
    connection.diagnostics(true);
    connection.open().unwrap().parent(101).unwrap();
    let log = std::fs::read_to_string(path).unwrap();
    assert!(log.len() < 256 && log.contains("op=AzureMock") && !log.contains("預約"));
    assert_eq!(
        dir.path()
            .join("sprint.previous.log")
            .metadata()
            .unwrap()
            .len(),
        256 * 1024
    );
}

#[cfg(windows)]
#[test]
fn windows_accepts_secure_request_options_without_sending_any_traffic() {
    let endpoint = Endpoint::new(&server(Mode::ReadOnly)).unwrap();
    let http = windows::WinHttp::open(&endpoint, "mock-only").unwrap();
    for (post, target) in [
        (
            false,
            "/tfs/v2/Example%20Collection/_apis/wit/workitems/17?$expand=Relations&api-version=7.0",
        ),
        (
            true,
            "/tfs/v2/Example%20Collection/_apis/wit/workitems/$Task?validateOnly=true&api-version=7.0",
        ),
    ] {
        drop(http.prepare(target, post).unwrap());
    }
}

#[cfg(windows)]
#[test]
fn session_secrets_never_reach_files_or_another_process_and_windows_handles_open_offline() {
    use zeroize::Zeroizing;
    let dir = tempdir().unwrap();
    let profile = Profile::open(Some(dir.path().into())).unwrap();
    let token = "mock-credential-only-no-requests";
    let conn = profile
        .configure(
            server(Mode::ReadOnly),
            Zeroizing::new(token.to_owned()),
            false,
        )
        .unwrap();
    let json = std::fs::read_to_string(dir.path().join("azure.json")).unwrap();
    assert!(!json.contains(token));
    assert!(profile.connection().unwrap().open().is_err());
    // WinHttpConnect only sets up a session. No request to any server is sent.
    drop(conn.open().unwrap());
    let mut different = server(Mode::Write);
    different.collection = "https://different.invalid/collection".into();
    profile.write("azure.json", &different).unwrap();
    assert!(conn.open().is_err());
    assert!(Profile::open(Some(r"\\invalid.example.test\share".into())).is_err());
}
