#[path = "support/selection.rs"]
mod selection;
use board_desktop::workspace::Workspace;

#[test]
fn dt_07_pinned_selection_after_lost_confirmation_and_later_observation() {
    selection::run(
        |path, _, decisions| {
            let work = Workspace::open(path).unwrap();
            for (intent, expected) in decisions {
                assert_eq!(work.lookup(intent).unwrap().as_ref(), Some(expected));
                assert_eq!(&selection::apply(&work, intent), expected);
            }
        },
        |path, data, unlink| {
            let work = Workspace::open(path).unwrap();
            assert_eq!(
                selection::apply(&work, unlink)["revision"],
                data["expected"]["unlinked"]["revision"]
            );
        },
    )
}
