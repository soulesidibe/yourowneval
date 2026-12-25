use super::*;

fn folder(text: &str) -> Folder {
    Folder::parse(text, None).unwrap()
}

#[test]
fn reads_unix_and_windows_folders() {
    assert_eq!(folder("/work/shop/").parts, ["work", "shop"]);
    assert_eq!(folder("/work/./shop/packages/..").parts, ["work", "shop"]);
    let windows = folder("C:\\work\\shop");
    assert_eq!(windows.drive, Some('c'));
    assert_eq!(windows.parts, ["work", "shop"]);
    assert!(Folder::parse("work/shop", None).is_none());
    assert!(Folder::parse("\\\\server\\share", None).is_none());
    assert!(Folder::parse("C:work", None).is_none());
}

#[test]
fn a_git_bash_path_is_the_same_windows_folder() {
    let root = folder("C:\\Work\\Shop");
    let bash = Folder::parse("/c/work/shop", Some(&root)).unwrap();
    assert!(root.same(&bash));
    let below = Folder::parse("/c/work/shop/packages", Some(&root)).unwrap();
    assert!(root.holds(&below) && !root.same(&below));
    assert!(root.same(&Folder::parse("c:/work/shop", Some(&root)).unwrap()));
    // On another drive, or with a folder that Git Bash makes up, the tool
    // cannot tell.
    assert!(!root.holds(&Folder::parse("/d/work/shop", Some(&root)).unwrap()));
    assert!(Folder::parse("/tmp/x", Some(&root)).is_none());
    // On Unix, `/c/work/shop` is only a path.
    let unix = folder("/work/shop");
    assert!(!unix.holds(&Folder::parse("/c/work/shop", Some(&unix)).unwrap()));
    assert!(!unix.holds(&Folder::parse("C:\\work\\shop", Some(&unix)).unwrap()));
}

#[test]
fn the_names_of_a_unix_folder_keep_their_case() {
    assert!(!folder("/work/Shop").same(&folder("/work/shop")));
}

fn all() -> RootRule {
    RootRule {
        folders: Vec::new(),
    }
}

#[test]
fn a_windows_project_gives_the_same_results() {
    let mut disk = Disk::default();
    let root = "C:\\work\\shop";
    for (cwd, command, want) in [
        ("C:\\work\\shop", "npm test", Call::Followed),
        (
            "C:\\work\\shop\\packages",
            "cd /c/work/shop && npm test",
            Call::Followed,
        ),
        ("c:\\WORK\\shop", "npm test", Call::Followed),
        ("C:\\work\\shop", "cd /tmp && ls", Call::NotACheck),
        ("C:\\work\\shop\\packages", "npm test", Call::NotACheck),
    ] {
        assert_eq!(
            check_call(&all(), command, Some(cwd), root, None, &mut disk),
            want,
            "{command}"
        );
    }
}

#[test]
fn the_deepest_root_that_holds_the_shell_is_used() {
    let roots = ["/work/shop", "/work/shop/packages/app"];
    assert_eq!(
        pick(&roots, Some("/work/shop/packages/app/src")),
        Some("/work/shop/packages/app")
    );
    assert_eq!(pick(&roots, Some("/work/shop/docs")), Some("/work/shop"));
    assert_eq!(pick(&roots, Some("/home/me")), Some("/work/shop"));
    assert_eq!(pick(&roots, None), Some("/work/shop"));
    assert_eq!(pick(&[], Some("/work/shop")), None);
}

#[test]
fn each_folder_is_read_once() {
    let mut disk = Disk::default();
    for _ in 0..3 {
        check_call(
            &all(),
            "cd a/b && ls",
            Some("/work/nowhere"),
            "/work/nowhere",
            None,
            &mut disk,
        );
    }
    // The folder does not exist, so the folders between are not read.
    assert_eq!(disk.seen.len(), 1);
}

#[test]
fn the_home_folder_is_read_on_windows_and_unix() {
    let mut disk = Disk::default();
    for (home, root, command, want) in [
        (
            "/home/me",
            "/home/me/shop",
            "cd ~/shop && ls",
            Call::Followed,
        ),
        (
            "/home/me/",
            "/home/me/shop",
            "cd $HOME/shop",
            Call::Followed,
        ),
        ("/home/me", "/home/me", "cd ~ && ls", Call::Followed),
        ("/home/me", "/home/me", "cd && ls", Call::Followed),
        // Home is out of the project, as for `cd /home && cd me/shop`.
        (
            "/home/me",
            "/home/me/shop",
            "cd && cd shop && ls",
            Call::NotACheck,
        ),
        ("/home/me", "/home/me", "pushd && ls", Call::NotACheck),
        (
            "/home/me",
            "/home/me",
            "cd $HOME.old && ls",
            Call::NotACheck,
        ),
        ("/home/me", "/home/me", "cd ${HOME}x && ls", Call::NotACheck),
        (
            "C:\\Users\\me",
            "C:\\Users\\me\\shop",
            "cd ~/shop && ls",
            Call::Followed,
        ),
        (
            "C:\\Users\\me",
            "C:\\Users\\me\\shop",
            "cd ~/Shop && ls",
            Call::Followed,
        ),
        ("relative", "/home/me", "cd ~ && ls", Call::NotACheck),
    ] {
        let found = check_call(&all(), command, Some(root), root, Some(home), &mut disk);
        assert_eq!(found, want, "{home} {command}");
    }
}
