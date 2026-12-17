use proptest::prelude::*;

use super::*;

/// An AppDir with the icons the AppImage carries: two PNG sizes and the SVG.
fn appdir(menu: &AppMenu) -> PathBuf {
    let dir = menu.data_home.parent().unwrap().join("appdir");
    for (size, ext) in [("32x32", "png"), ("256x256", "png"), ("scalable", "svg")] {
        let apps = dir.join("usr/share/icons/hicolor").join(size).join("apps");
        fs::create_dir_all(&apps).unwrap();
        fs::write(apps.join(format!("{}.{ext}", crate::APP_ID)), size).unwrap();
    }
    dir
}

/// Every file under `dir`, relative to it, sorted.
fn files(dir: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                out.push(p.strip_prefix(root).unwrap().display().to_string());
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

#[test]
fn the_entry_is_the_packaged_one_pointing_at_the_appimage() {
    let text = entry(Path::new("/home/u/Apps/featherplay-x86_64.AppImage")).unwrap();
    assert_eq!(
        key(&text, "Exec"),
        Some("\"/home/u/Apps/featherplay-x86_64.AppImage\" %u")
    );
    assert_eq!(
        key(&text, "TryExec"),
        Some("/home/u/Apps/featherplay-x86_64.AppImage")
    );
    assert_eq!(
        key(&text, "MimeType"),
        Some("x-scheme-handler/featherplay;")
    );
    assert_eq!(key(&text, "Icon"), Some(crate::APP_ID));
    assert_eq!(key(&text, "StartupWMClass"), Some(crate::APP_ID));
    assert_eq!(key(&text, MARK), Some("true"));
    assert_eq!(
        text.matches("Exec=").count(),
        2,
        "Exec and TryExec, once each"
    );
    let odd = entry(Path::new("/home/u/My $Apps/100%/a\\b.AppImage")).unwrap();
    assert_eq!(
        key(&odd, "Exec"),
        Some("\"/home/u/My \\\\$Apps/100%%/a\\\\\\\\b.AppImage\" %u")
    );
    assert_eq!(
        key(&odd, "TryExec"),
        Some("/home/u/My $Apps/100%/a\\\\b.AppImage")
    );
    assert!(entry(Path::new("/home/u/a\nExec=evil")).is_err());
    assert!(entry(Path::new("relative.AppImage")).is_err());
}

#[test]
fn add_refresh_and_remove_leave_nothing_behind() {
    let menu = AppMenu::for_tests("app-menu");
    menu.remove_for_tests();
    let dir = appdir(&menu);
    let image = Path::new("/home/u/featherplay.AppImage");
    assert_eq!(menu.state(image), State::Off);
    assert!(
        !menu.refresh(image, &dir).unwrap(),
        "nothing there: nothing made"
    );

    menu.add(image, &dir).unwrap();
    assert_eq!(menu.state(image), State::On);
    let id = crate::APP_ID;
    assert_eq!(
        files(&menu.data_home),
        [
            format!("applications/{id}.desktop"),
            format!("icons/hicolor/256x256/apps/{id}.png"),
            format!("icons/hicolor/32x32/apps/{id}.png"),
            format!("icons/hicolor/scalable/apps/{id}.svg"),
        ]
    );
    assert!(!menu.refresh(image, &dir).unwrap(), "in place: untouched");

    // Moved: the next start points the entry at the new place.
    let moved = Path::new("/opt/apps/featherplay.AppImage");
    assert!(menu.refresh(moved, &dir).unwrap());
    let text = fs::read_to_string(menu.entry_file()).unwrap();
    assert_eq!(text, entry(moved).unwrap());

    // A default xdg-mime wrote, beside another app's for another scheme.
    fs::create_dir_all(&menu.config_home).unwrap();
    let list = menu.config_home.join("mimeapps.list");
    fs::write(
        &list,
        format!("[Default Applications]\nx-scheme-handler/featherplay={id}.desktop\nx-scheme-handler/https=firefox.desktop\n"),
    )
    .unwrap();

    menu.remove().unwrap();
    assert_eq!(menu.state(moved), State::Off);
    assert_eq!(files(&menu.data_home), Vec::<String>::new());
    assert!(
        !menu.data_home.join("icons").exists(),
        "no empty folders left"
    );
    assert_eq!(
        fs::read_to_string(&list).unwrap(),
        "[Default Applications]\nx-scheme-handler/https=firefox.desktop\n"
    );
    menu.remove().unwrap();

    // A list that named only featherplay goes with it.
    menu.add(image, &dir).unwrap();
    fs::write(
        &list,
        format!("[Default Applications]\nx-scheme-handler/featherplay={id}.desktop\n\n[Added Associations]\n"),
    )
    .unwrap();
    menu.remove().unwrap();
    assert!(!list.exists());
    assert!(!menu.applications().exists());
    menu.remove_for_tests();
}

/// The .tar.gz's entry (no mark) is the user's: another app's, never rewritten or removed
/// for an AppImage.
#[test]
fn the_archives_entry_is_left_alone() {
    let menu = AppMenu::for_tests("app-menu-archive");
    menu.remove_for_tests();
    let dir = appdir(&menu);
    fs::create_dir_all(menu.applications()).unwrap();
    fs::write(menu.entry_file(), PACKAGED).unwrap();
    let image = Path::new("/home/u/featherplay.AppImage");
    assert_eq!(menu.state(image), State::ByOtherApp(menu.entry_file()));
    assert!(!menu.refresh(image, &dir).unwrap());
    menu.remove().unwrap();
    assert_eq!(fs::read_to_string(menu.entry_file()).unwrap(), PACKAGED);
    menu.remove_for_tests();
}

/// AppImageLauncher and Gear Lever write their own entry: found in the user's or the
/// system's folder by the AppImage's path, quoted or not, and only that path.
#[test]
fn another_apps_entry_is_found_by_the_appimage_path() {
    let menu = AppMenu::for_tests("app-menu-other");
    menu.remove_for_tests();
    let image = Path::new("/home/u/Applications/featherplay-x86_64_abc.AppImage");
    let user = menu.applications();
    let system = menu.data_dirs[0].join("applications");
    fs::create_dir_all(&user).unwrap();
    fs::create_dir_all(&system).unwrap();
    fs::write(
        user.join("other.desktop"),
        "[Desktop Entry]\nExec=/home/u/Applications/featherplay-x86_64_abc.AppImage.old %u\n",
    )
    .unwrap();
    assert_eq!(
        menu.state(image),
        State::Off,
        "another path only begins the same"
    );

    let launcher = system.join("appimagekit_0f3c-featherplay.desktop");
    fs::write(
        &launcher,
        "[Desktop Entry]\nName=featherplay\nExec=\"/home/u/Applications/featherplay-x86_64_abc.AppImage\" %u\n",
    )
    .unwrap();
    assert_eq!(menu.state(image), State::ByOtherApp(launcher.clone()));

    let gear = user.join("gearlever_featherplay_1a2b.desktop");
    fs::write(
        &gear,
        "[Desktop Entry]\nExec=env X=1 sh\nTryExec=/home/u/Applications/featherplay-x86_64_abc.AppImage\n",
    )
    .unwrap();
    assert_eq!(
        menu.state(image),
        State::ByOtherApp(gear),
        "the user's folder first"
    );

    // Ours wins: the switch can take it away.
    menu.add(image, &appdir(&menu)).unwrap();
    assert_eq!(menu.state(image), State::On);
    menu.remove().unwrap();
    assert!(launcher.is_file(), "another app's entry stays");
    menu.remove_for_tests();
}

#[test]
fn only_featherplays_default_goes() {
    let id = format!("{}.desktop", crate::APP_ID);
    assert_eq!(without_default("[Default Applications]\n"), None);
    assert_eq!(
        without_default(&format!(
            "[Default Applications]\nx-scheme-handler/featherplay=other.desktop;{id};\n[Added Associations]\nx-scheme-handler/featherplay={id};\n"
        ))
        .as_deref(),
        Some(
            "[Default Applications]\nx-scheme-handler/featherplay=other.desktop;\n[Added Associations]\n"
        )
    );
    assert_eq!(
        without_default("x-scheme-handler/featherplay=other.desktop\n"),
        None
    );
}

/// Taking the default out rewrites `mimeapps.list` whole, through a link to it too: the link
/// stays a link, the file keeps its permissions, and no temporary file is left.
#[test]
fn forgetting_the_default_replaces_the_list_whole_and_keeps_its_link_and_mode() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::var_os("FEATHERPLAY_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join(format!("test-mimeapps-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let dotfiles = dir.join("dotfiles");
    fs::create_dir_all(&dotfiles).unwrap();
    let real = dotfiles.join("mimeapps.list");
    let id = format!("{}.desktop", crate::APP_ID);
    fs::write(
        &real,
        format!("[Default Applications]\ntext/html=firefox.desktop\nx-scheme-handler/featherplay={id};\n"),
    )
    .unwrap();
    fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).unwrap();
    let list = dir.join("mimeapps.list");
    std::os::unix::fs::symlink(&real, &list).unwrap();

    forget_default(&list).unwrap();

    assert!(
        fs::symlink_metadata(&list)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(
        fs::read_to_string(&real).unwrap(),
        "[Default Applications]\ntext/html=firefox.desktop\n"
    );
    assert_eq!(
        fs::metadata(&real).unwrap().permissions().mode() & 0o777,
        0o640
    );
    assert_eq!(
        fs::read_dir(&dotfiles).unwrap().count(),
        1,
        "a temporary file stayed"
    );
    let _ = fs::remove_dir_all(&dir);
}

proptest! {
    /// Whatever a `mimeapps.list` holds, taking featherplay's default out keeps every line that
    /// doesn't name it, never leaves it named, and a second pass finds nothing to do.
    #[test]
    fn forgetting_the_default_keeps_the_rest(
        lines in proptest::collection::vec(
            prop_oneof![
                "[a-zA-Z ]{0,12}",
                "\\[[A-Za-z ]{1,20}\\]",
                "x-scheme-handler/[a-z]{1,12}=[a-z.;]{0,24}",
                "x-scheme-handler/featherplay=((other|dev\\.candygoogy\\.featherplay)\\.desktop;){0,3}",
            ],
            0..8,
        )
    ) {
        let text = lines.join("\n") + "\n";
        let id = format!("{}.desktop", crate::APP_ID);
        match without_default(&text) {
            None => prop_assert!(!text.lines().any(|l| l.starts_with(SCHEME) && l.contains(&id))),
            Some(out) => {
                prop_assert!(!out.lines().any(|l| l.starts_with(SCHEME) && l.contains(&id)));
                let kept: Vec<&str> = text.lines().filter(|l| !l.starts_with(SCHEME)).collect();
                let left: Vec<&str> = out.lines().filter(|l| !l.starts_with(SCHEME)).collect();
                prop_assert_eq!(kept, left);
                prop_assert_eq!(without_default(&out), None);
            }
        }
    }

    /// Any absolute path without control characters makes an entry whose `Exec` and
    /// `TryExec` name it, which `starts` recognises.
    #[test]
    fn an_entry_starts_its_own_appimage(path in "/[^\\x00-\\x1f\\x7f-\\x9f]{0,39}[a-zA-Z0-9]") {
        let image = Path::new(&path);
        let text = entry(image).unwrap();
        prop_assert_eq!(text.lines().filter(|l| l.starts_with("Exec=")).count(), 1);
        prop_assert_eq!(key(&text, MARK), Some("true"));
        if !path.contains('\\') {
            prop_assert!(starts(&text, &path));
        }
    }
}
