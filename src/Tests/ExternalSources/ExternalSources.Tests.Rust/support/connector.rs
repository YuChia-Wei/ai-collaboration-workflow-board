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
    methods: Vec<&'static str>,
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
    fn exchange(
        &mut self,
        path: &str,
        body: Option<&[u8]>,
        request: azure::Request,
    ) -> Result<(u16, Vec<u8>)> {
        let mut data = self.0.borrow_mut();
        data.methods.push(request.method());
        data.calls.push((
            path.into(),
            body.map(|bytes| serde_json::from_slice(bytes).unwrap()),
            request.patch_body(),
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
    given_settings(server(mode))
}

fn given_settings(settings: Settings) -> (TempDir, Client, Script) {
    let dir = tempdir().unwrap();
    let profile = Profile::open(Some(dir.path().into())).unwrap();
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

#[test]
fn testing_a_write_draft_only_reads_iterations_and_leaves_no_configuration() {
    let dir = tempdir().unwrap();
    let profile = Profile::open(Some(dir.path().into())).unwrap();
    let mut draft = server(Mode::Write);
    let mut script = Script::default();
    script.answer(json!({"value":[]}));
    assert_eq!(azure::probe(&profile, &draft, &mut script).unwrap(), 0);
    draft.team.clear();
    script.answer(json!({"value":[{"id":SPRINT,"name":"第一期"}]}));
    assert_eq!(azure::probe(&profile, &draft, &mut script).unwrap(), 1);
    let data = script.0.borrow();
    assert!(
        data.calls[0]
            .0
            .contains("/Test%20Project/Team%201/_apis/work/teamsettings/iterations?")
    );
    assert!(
        data.calls[1]
            .0
            .contains("/Test%20Project/_apis/work/teamsettings/iterations?")
    );
    assert!(
        data.calls
            .iter()
            .all(|(_, body, patch)| body.is_none() && !patch)
    );
    assert!(!dir.path().join("azure.json").exists());
}

#[test]
fn discovery_before_save_uses_collection_and_selected_guid_only() {
    let dir = tempdir().unwrap();
    let profile = Profile::open(Some(dir.path().into())).unwrap();
    let mut draft = server(Mode::ReadOnly);
    draft.project.clear();
    draft.team.clear();
    let mut script = Script::default();
    script
        .answer(json!({"value":[{"name":"測試 A","id":SPRINT,"url":"https://untrusted.invalid"}]}));
    script.answer(json!({"value":[{"name":"平台組","id":SPRINT}]}));
    let projects = azure::directory(&profile, &draft, None, &mut script, || false).unwrap();
    let teams = azure::directory(&profile, &draft, Some(projects[0].id), &mut script, || {
        false
    })
    .unwrap();
    assert_eq!(projects[0].name, "測試 A");
    assert_eq!(teams[0].name, "平台組");
    let data = script.0.borrow();
    let base = "/tfs/v2/Default%20Collection/_apis/projects";
    assert_eq!(data.calls.len(), 2);
    assert!(data.calls[0].0.starts_with(&format!("{base}?")));
    assert!(
        data.calls[1]
            .0
            .starts_with(&format!("{base}/{SPRINT}/teams?"))
    );
    assert!(
        data.calls
            .iter()
            .all(|(path, body, patch)| path.contains("api-version=7.0")
                && body.is_none()
                && !patch)
    );
    assert!(!dir.path().join("azure.json").exists());
}

#[test]
fn directory_paging_stops_on_duplicates_cancellation_and_access_denial() {
    let dir = tempdir().unwrap();
    let profile = Profile::open(Some(dir.path().into())).unwrap();
    let draft = server(Mode::ReadOnly);
    let mut script = Script::default();
    let page = (1..=100)
        .map(|i| json!({"name":format!("Project {i}"),"id":uuid::Uuid::from_u128(i).to_string()}))
        .collect::<Vec<_>>();
    script.answer(json!({"value":page}));
    script.answer(json!({"value":page}));
    assert!(azure::directory(&profile, &draft, None, &mut script, || false).is_err());
    assert!(script.0.borrow().calls[1].0.contains("$skip=100"));
    assert!(azure::directory(&profile, &draft, None, &mut script, || true).is_err());
    script.push(403, json!({"message":"SECRET"}));
    let fault = azure::directory(&profile, &draft, None, &mut script, || false).unwrap_err();
    assert_eq!(fault.http, Some(403));
    assert!(!fault.to_string().contains("SECRET"));
}
fn item(id: u32, kind: &str, title: &str) -> Value {
    json!({"id":id,"rev":3,"fields":{
        "System.TeamProject":"Test Project","System.WorkItemType":kind,
        "System.Title":title,"System.State":"Active","System.AssignedTo":{"uniqueName":"private@example.test"},
        "System.IterationPath":"Test Project\\old","System.AreaPath":"Test Project\\Area"
    }})
}
#[test]
fn card_text_and_discussion_are_scoped_plain_text_and_deleted_comments_are_hidden() {
    let (_dir, mut client, script) = given(Mode::ReadOnly);
    let mut bug = item(17, "Bug", "取消預約");
    bug["fields"]["System.Description"] = json!(
        "<p>取消 &amp; 重試</p><div>空位 &lt; 1</div><img src='https://invalid.example/image'>"
    );
    bug["fields"]["Microsoft.VSTS.TCM.ReproSteps"] = json!("A<br>B");
    script.answer(bug);
    script.answer(json!({"comments":[
        {"workItemId":17,"text":"<div>請確認</div>","createdBy":{"displayName":"阿明"},"createdDate":"2026-10-01T01:15:00Z"},
        {"workItemId":17,"isDeleted":true,"text":"隱藏"}],
        "continuationToken":"x&y#z","nextPage":"https://invalid.example/unsafe"}));
    script.answer(json!({"comments":[{"workItemId":18,"text":"禁止越界"}]}));
    let card = client.card(17).unwrap();
    assert_eq!(card.description, "取消 & 重試\n空位 < 1");
    assert_eq!(card.repro_steps, "A\nB");
    let page = client.comments(17, None).unwrap();
    assert_eq!(page.comments.len(), 1);
    assert_eq!(page.comments[0].author, "阿明");
    assert_eq!(page.comments[0].text, "請確認");
    assert!(client.comments(17, page.next.as_deref()).is_err());
    let data = script.0.borrow();
    assert_eq!(data.calls.len(), 3);
    assert!(data.calls.iter().all(|c| c.1.is_none()));
    let next = &data.calls[2].0;
    assert!(next.contains("Project/_apis/wit/workitems/17/comments?"));
    assert!(next.contains("continuationToken=x%26y%23z"));
    assert!(next.contains("api-version=7.0-preview.3"));
}
#[test]
fn state_change_rechecks_revision_and_validates_the_same_patch_before_writing() {
    let (_dir, mut client, script) = given(Mode::Write);
    script.answer(story());
    script.answer(story());
    script.answer(json!({"id":17,"rev":4}));
    script.answer(json!({"id":17,"rev":4}));
    let before = client.inspect(17).unwrap().item;
    client
        .move_card(&before, &Move::State("Closed".into()))
        .unwrap();
    let data = script.0.borrow();
    let calls = &data.calls;
    assert_eq!(calls.len(), 4);
    assert_eq!(data.methods, ["GET", "GET", "PATCH", "PATCH"]);
    assert!(
        calls[2]
            .0
            .ends_with("/workitems/17?validateOnly=true&api-version=7.0")
    );
    assert!(calls[3].0.ends_with("/workitems/17?api-version=7.0"));
    assert!(calls[2].2 && calls[3].2);
    assert_eq!(calls[2].1, calls[3].1);
    assert_eq!(
        calls[3].1.as_ref().unwrap(),
        &json!([
        {"op":"test","path":"/rev","value":3},
        {"op":"add","path":"/fields/System.State","value":"Closed"}])
    );
}

#[test]
fn no_patch_in_read_only_mode_or_for_a_stale_revision() {
    for mode in [Mode::ReadOnly, Mode::Write] {
        let (_dir, mut client, script) = given(mode);
        script.answer(story());
        let mut before = client.inspect(17).unwrap().item;
        if mode == Mode::Write {
            before.revision -= 1;
            script.answer(story());
        }
        assert!(
            client
                .move_card(&before, &Move::State("Closed".into()))
                .is_err()
        );
        assert!(script.0.borrow().calls.iter().all(|c| c.1.is_none()));
    }
}

#[test]
fn offline_moves_persist_but_do_not_cascade_across_iterations() {
    let dir = tempdir().unwrap();
    let profile = Profile::open(Some(dir.path().into())).unwrap();
    let mut client = profile.connection().unwrap().open().unwrap();
    let sprints = client.iterations().unwrap();
    let bug = client.inspect(102).unwrap().item;
    client
        .move_card(&bug, &Move::State("Resolved".into()))
        .unwrap();
    assert!(
        client
            .move_card(&bug, &Move::State("Closed".into()))
            .is_err()
    );
    let task = client.inspect(202).unwrap().item;
    assert!(
        client
            .move_card(&task, &Move::Parent(Some(Box::new(bug))))
            .is_err()
    );
    let bug = client.inspect(102).unwrap().item;
    assert_eq!(bug.state, "Resolved");
    let sibling = client.inspect(103).unwrap().item;
    client
        .move_card(
            &sibling,
            &Move::Order {
                iteration: sprints[0].clone(),
                neighbor: Box::new(bug.clone()),
                after: false,
            },
        )
        .unwrap();
    let ids: Vec<_> = client
        .board(None)
        .unwrap()
        .0
        .items
        .into_iter()
        .map(|i| i.id)
        .collect();
    assert!(ids.iter().position(|&id| id == 103) < ids.iter().position(|&id| id == 102));
    client
        .move_card(&task, &Move::Parent(Some(Box::new(bug.clone()))))
        .unwrap();
    client
        .move_card(&bug, &Move::Iteration(sprints[1].clone()))
        .unwrap();
    let mut fresh = profile.connection().unwrap().open().unwrap();
    let task = fresh.inspect(202).unwrap().item;
    assert_eq!(task.parent, Some(102));
    assert_eq!(task.iteration, sprints[0].path);
    assert_eq!(fresh.inspect(102).unwrap().item.iteration, sprints[1].path);
}

#[test]
fn reparent_preserves_other_relations_and_rebuilds_the_url_locally() {
    let (_dir, mut client, script) = given(Mode::Write);
    let mut work = item(5, "Task", "target");
    work["fields"]["System.Parent"] = json!(2);
    work["relations"] = json!([
        {"rel":"AttachedFile","url":"https://other.invalid/file"},
        {"rel":"System.LinkTypes.Hierarchy-Reverse","url":"https://other.invalid/_apis/wit/workItems/2"}]);
    for _ in 0..2 {
        script.answer(work.clone());
        script.answer(story());
    }
    script.answer(json!({"id":5}));
    script.answer(json!({"id":5}));
    let child = client.inspect(5).unwrap().item;
    let target = client.inspect(17).unwrap().item;
    client
        .move_card(&child, &Move::Parent(Some(Box::new(target))))
        .unwrap();
    let data = script.0.borrow();
    let patch = data.calls.last().unwrap().1.as_ref().unwrap();
    assert_eq!(patch[1], json!({"op":"remove","path":"/relations/1"}));
    assert_eq!(
        patch[2]["value"]["url"],
        "https://board.example.test:8443/tfs/v2/Default%20Collection/_apis/wit/workItems/17"
    );
    assert!(
        data.calls
            .iter()
            .all(|call| !call.0.contains("other.invalid"))
    );
}

fn calendar(path: &str) -> Value {
    json!({"value":[{"id":SPRINT,"name":"24","path":path,"attributes":{"timeFrame":"current"}}]})
}

#[test]
fn ordering_uses_wiql_rank_not_batch_order_and_the_iteration_patch_route() {
    let (_dir, mut client, script) = given(Mode::Write);
    let a = item(2, "Task", "source");
    let b = item(4, "Task", "target");
    script.answer(a.clone());
    script.answer(b.clone());
    script.answer(calendar(r"Test Project\old"));
    script.answer(calendar(r"Test Project\old"));
    script.answer(json!({"workItems":[{"id":3},{"id":4},{"id":2}]}));
    script.answer(json!({"value":[a,item(3,"Task","middle"),b]}));
    script.answer(json!({"value":[{"id":2,"order":8}]}));
    let card = client.inspect(2).unwrap().item;
    let neighbor = client.inspect(4).unwrap().item;
    let iteration = client.iterations().unwrap().remove(0);
    client
        .move_card(
            &card,
            &Move::Order {
                iteration,
                neighbor: Box::new(neighbor),
                after: false,
            },
        )
        .unwrap();
    let data = script.0.borrow();
    let (path, body, patch) = data.calls.last().unwrap();
    assert!(path.ends_with(&format!(
        "/Team%201/_apis/work/iterations/{SPRINT}/workitemsorder?api-version=7.0"
    )));
    assert_eq!(data.methods.last(), Some(&"PATCH"));
    assert!(!patch);
    assert_eq!(
        body.as_ref().unwrap(),
        &json!({"parentId":0,"previousId":3,"nextId":4,"ids":[2]})
    );
}

#[test]
fn an_unranked_process_can_be_read_but_never_receives_a_reorder_request() {
    let mut settings = server(Mode::Write);
    settings.team.clear();
    let (_dir, mut client, net) = given_settings(settings);
    for _ in 0..2 {
        net.answer(calendar(r"Test Project\old"));
        net.push(400, json!({}));
        net.push(400, json!({}));
        net.answer(json!({"workItems":[{"id":4},{"id":2}]}));
        net.answer(json!({"value":[item(2,"Task","left"),item(4,"Task","right")]}));
    }
    net.answer(json!({"value":[{"id":2}]}));
    let (board, _) = client.board(None).unwrap();
    let (items, iteration) = (board.items, board.sprint);
    assert_eq!(items.iter().map(|i| i.id).collect::<Vec<_>>(), [4, 2]);
    let error = client
        .move_card(
            &items[1],
            &Move::Order {
                iteration,
                neighbor: Box::new(items[0].clone()),
                after: false,
            },
        )
        .unwrap_err();
    assert!(error.to_string().contains("排序欄位"));
    assert!(!net.0.borrow().methods.contains(&"PATCH"));
}

#[test]
fn a_changed_sprint_or_a_failed_validate_only_cannot_commit_a_move() {
    let (_dir, mut client, script) = given(Mode::Write);
    script.answer(story());
    script.answer(calendar(r"Test Project\Next"));
    script.answer(story());
    script.answer(calendar(r"Test Project\old"));
    script.answer(story());
    script.answer(calendar(r"Test Project\Next"));
    script.push(400, json!({"error":"rejected"}));
    let card = client.inspect(17).unwrap().item;
    let target = Move::Iteration(client.iterations().unwrap().remove(0));
    assert!(client.move_card(&card, &target).is_err());
    assert!(client.move_card(&card, &target).is_err());
    let data = script.0.borrow();
    assert_eq!(data.methods.iter().filter(|v| **v == "PATCH").count(), 1);
    let last = data.calls.last().unwrap();
    assert!(last.0.contains("validateOnly=true"));
    assert_eq!(
        last.1.as_ref().unwrap()[1]["path"],
        "/fields/System.IterationPath"
    );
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
        assigned_name: String::new(),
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
fn project_sprint_keeps_the_iteration_across_areas_and_follows_visible_parents_in_batches() {
    let mut cfg = server(Mode::ReadOnly);
    cfg.team.clear();
    let (_dir, mut client, net) = given_settings(cfg);
    let path = r"Test Project\Release's\Sprint 24";
    net.answer(json!({"value":[{"id":SPRINT,"path":path,"name":"24","attributes":{"timeFrame":"current"}}]}));
    net.answer(json!({"workItems":[{"id":17},{"id":18}]}));
    let mut story = story();
    story["fields"]["System.Parent"] = json!(9);
    story["fields"]["System.IterationPath"] = json!(path);
    let mut task = item(18, "Task", "demo");
    task["fields"]["System.Parent"] = json!(17);
    task["fields"]["System.IterationPath"] = json!(path);
    task["fields"]["System.AreaPath"] = json!(r"Test Project\Other");
    net.answer(json!({"value":[task, story]}));
    let mut feature = item(9, "Feature", "Feature");
    feature["fields"]["System.Parent"] = json!(5);
    net.answer(json!({"value":[feature]}));
    net.answer(json!({"value":[item(5, "Epic", "Epic")]}));
    let (board, _) = client.board(None).unwrap();
    assert_eq!(
        board.items.iter().map(|i| i.id).collect::<Vec<_>>(),
        [17, 18, 9, 5]
    );
    let data = net.0.borrow();
    let query = &data.calls[1];
    assert!(
        query
            .0
            .ends_with("/Test%20Project/_apis/wit/wiql?$top=10001&api-version=7.0")
    );
    let text = query.1.as_ref().unwrap()["query"].as_str().unwrap();
    assert!(text.contains("[System.TeamProject] = @project") && text.contains(path));
    assert_eq!(data.calls[3].1.as_ref().unwrap()["errorPolicy"], "Omit");
    assert!(!data.calls.iter().any(|c| c.2));
}

#[test]
fn omitted_and_foreign_ancestors_do_not_hide_local_work_or_leak_into_the_board() {
    let mut cfg = server(Mode::ReadOnly);
    cfg.team.clear();
    let (_dir, mut client, net) = given_settings(cfg);
    net.answer(json!({"value":[{"id":SPRINT,"path":"Test Project\\old","name":"24","attributes":{"timeFrame":"current"}}]}));
    net.answer(json!({"workItems":[{"id":17},{"id":18}]}));
    let mut first = story();
    first["fields"]["System.Parent"] = json!(9);
    first["fields"]["System.AssignedTo"]["displayName"] = json!("林小明");
    let mut other = item(18, "Bug", "issue");
    other["fields"]["System.Parent"] = json!(8);
    net.answer(json!({"value":[first, other]}));
    let mut foreign = item(8, "Feature", "private");
    foreign["fields"]["System.TeamProject"] = json!("Other");
    net.answer(json!({"value":[foreign]}));
    let (board, _) = client.board(None).unwrap();
    assert_eq!(board.items.len(), 2);
    assert_eq!(board.items[0].assigned_name, "林小明");
    assert_eq!(
        net.0.borrow().calls[3].1.as_ref().unwrap()["ids"],
        json!([8, 9])
    );
}

#[test]
fn cross_iteration_portfolio_and_inspection_are_read_only() {
    let (_dir, mut client, net) = given(Mode::Write);
    net.answer(json!({"workItems":[{"id":1},{"id":2}]}));
    net.answer(json!({"value":[item(1,"Epic","one"), item(2,"Feature","two")]}));
    let portfolio = client.portfolio().unwrap();
    assert_eq!(portfolio.len(), 2);
    let query = net.0.borrow().calls[0].1.clone().unwrap();
    assert!(
        query["query"]
            .as_str()
            .unwrap()
            .contains("IN ('Epic', 'Feature')")
    );
    assert!(!query["query"].as_str().unwrap().contains("IterationPath"));
    net.answer(item(2, "Feature", "two"));
    assert_eq!(client.inspect(2).unwrap().item.kind, "Feature");
    net.answer(item(2, "Feature", "two"));
    assert!(client.preview(2, &draft()).is_err());
    assert!(!net.0.borrow().calls.iter().any(|c| c.2));
}

#[test]
fn calendars_are_resolved_on_demand_and_never_follow_server_links() {
    let (_dir, client, mut net) = given(Mode::ReadOnly);
    net.answer(json!({"id":SPRINT,"name":"Test Project","url":"https://other.invalid"}));
    net.answer(json!({"value":[{"id":uuid::Uuid::from_u128(7).to_string(),"name":"另一組"}]}));
    let rows = azure::calendars(&client.connection, &mut net).unwrap();
    assert_eq!(rows[0].name, "另一組");
    let calls = &net.0.borrow().calls;
    assert!(
        calls[0]
            .0
            .ends_with("/_apis/projects/Test%20Project?api-version=7.0")
    );
    assert!(
        calls[1]
            .0
            .contains(&format!("/_apis/projects/{SPRINT}/teams?"))
    );
    assert!(
        calls
            .iter()
            .all(|c| c.0.starts_with("/tfs/v2/Default%20Collection/") && c.1.is_none())
    );
}

#[test]
fn unsafe_iteration_names_do_not_become_wiql() {
    for path in [
        "Other\\24",
        "Test Project\\a\" OR 1=1",
        "Test Project\\a\nb",
    ] {
        let mut cfg = server(Mode::ReadOnly);
        cfg.team.clear();
        let (_dir, mut client, net) = given_settings(cfg);
        net.answer(json!({"value":[{"id":SPRINT,"path":path,"name":"24","attributes":{"timeFrame":"current"}}]}));
        assert!(client.board(None).is_err());
        assert_eq!(net.0.borrow().calls.len(), 1);
    }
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
        drop(
            http.prepare(target, if post { "POST" } else { "GET" })
                .unwrap(),
        );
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
    // Returning from the workspace reuses only this process' profile. A separately opened
    // profile (including the CLI) cannot get the in-memory credential, even at the same path.
    let reopened = profile.clone().connection().unwrap();
    assert_eq!(reopened.token().unwrap().as_str(), token);
    let separate = Profile::open(Some(dir.path().into())).unwrap();
    assert!(separate.connection().unwrap().token().is_err());
    assert!(
        profile
            .configure(server(Mode::Write), Zeroizing::default(), false)
            .is_err()
    );
    // WinHttpConnect only sets up a session. No request to any server is sent.
    drop(conn.open().unwrap());
    profile.clear_session().unwrap();
    assert!(conn.open().is_err());
    assert!(reopened.token().is_err());
    assert!(profile.connection().unwrap().token().is_err());
    let conn = profile
        .configure(server(Mode::ReadOnly), Zeroizing::new(token.into()), false)
        .unwrap();
    let mut different = server(Mode::Write);
    different.collection = "https://different.invalid/collection".into();
    profile.write("azure.json", &different).unwrap();
    assert!(conn.open().is_err());
    assert!(profile.connection().unwrap().token().is_err());
    profile
        .write("azure.json", &server(Mode::ReadOnly))
        .unwrap();
    assert!(profile.connection().unwrap().token().is_err());
    assert!(Profile::open(Some(r"\\invalid.example.test\share".into())).is_err());
}
