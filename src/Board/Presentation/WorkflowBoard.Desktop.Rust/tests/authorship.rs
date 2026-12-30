#[path = "support/handoff.rs"]
mod handoff;
use board_desktop::workspace::Workspace;

#[test]
fn reopened_task_keeps_the_reporters_evidence_and_the_successors_result() {
    for complete in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let (product, revision, expected) = handoff::given(dir.path(), complete);
        let work = Workspace::open(dir.path()).unwrap();
        let summary = work.snapshot(product).unwrap();
        assert_eq!(summary.workflows[0]["revision"], revision);
        assert!(work.review(product, "notice", revision - 1).is_err());
        let review = work.review(product, "notice", revision).unwrap();
        let task = &review["tasks"][0];
        assert_eq!(task["progress"], expected["progress"]);
        assert_eq!(
            review["evidence"][0]["id"],
            expected["progress"]["evidence_ids"][0]
        );
        if complete {
            assert!(task["assignment"].is_null());
            assert_eq!(task["status"], "completed");
            assert_eq!(
                task["result"]["actor"]["subject_id"],
                expected["completedBy"]
            );
            assert_eq!(task["result"]["completed_at"], expected["completedAt"]);
            for field in ["summary", "criterion_results"] {
                assert_eq!(task["result"][field], expected["result"][field]);
            }
        } else {
            assert!(task["result"].is_null());
            assert_eq!(
                task["assignment"]["actor"]["subject_id"],
                expected["completedBy"]
            );
            assert_eq!(
                task["assignment"]["ref"]["generation"],
                expected["generation"]
            );
            assert_eq!(task["can_report"], false);
        }
    }
}
