use super::*;

#[test]
fn put_get_with_either_separator_any_case_and_dot_segments() {
    let v = Vfs::new();
    v.put("/Plans/Site.dxf", b"abc".to_vec()).unwrap();
    for p in ["Plans/Site.dxf", "/plans/site.DXF", "plans\\site.dxf", "./plans/x/../Site.dxf", "  plans//site.dxf  "] {
        assert_eq!(v.get(p).as_deref().map(Vec::as_slice), Some(&b"abc"[..]), "{p}");
        assert!(v.has_file(p) && v.is_file(p), "{p}");
    }
    assert!(v.has_dir("plans") && v.has_dir("/PLANS/") && v.has_dir(""));
    assert!(!v.has_file("plans"));
    // Replacing keeps the case it was put with first.
    v.put("plans/SITE.dxf", b"new".to_vec()).unwrap();
    assert_eq!(v.list("plans", false).unwrap(), vec![VfsEntry { path: "Plans/Site.dxf".into(), dir: false, size: 3 }]);
    assert_eq!(v.usage(), (1, 3));
}

#[test]
fn list_root_nested_and_recursive() {
    let v = Vfs::new();
    v.put("a.txt", b"1".to_vec()).unwrap();
    v.put("lib/x/b.lsp", b"22".to_vec()).unwrap();
    v.mkdir("empty/inner").unwrap();
    let root = v.list("/", false).unwrap();
    let names: Vec<(&str, bool)> = root.iter().map(|e| (e.path.as_str(), e.dir)).collect();
    assert_eq!(names, vec![("a.txt", false), ("empty", true), ("lib", true)]);
    let all = v.list("", true).unwrap();
    let names: Vec<&str> = all.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(names, vec!["a.txt", "empty", "empty/inner", "lib", "lib/x", "lib/x/b.lsp"]);
    assert_eq!(v.list("lib", false).unwrap(), vec![VfsEntry { path: "lib/x".into(), dir: true, size: 0 }]);
    assert!(v.list("nothing", false).unwrap().is_empty());
    assert!(matches!(v.list("a.txt", false), Err(VfsError::NotDir(_))));
}

#[test]
fn remove_file_directory_and_root() {
    let v = Vfs::new();
    v.put("d/a", vec![1; 10]).unwrap();
    v.put("d/e/b", vec![1; 5]).unwrap();
    v.put("c", vec![1]).unwrap();
    v.mkdir("d/f").unwrap();
    assert_eq!(v.remove("missing").unwrap(), 0);
    assert_eq!(v.remove("C").unwrap(), 1);
    assert_eq!(v.remove("d").unwrap(), 3);
    assert_eq!(v.usage(), (0, 0));
    assert!(v.is_empty());
    v.put("z", vec![1]).unwrap();
    assert_eq!(v.remove("/").unwrap(), 1);
    assert!(v.is_empty());
}

#[test]
fn files_and_folders_do_not_collide() {
    let v = Vfs::new();
    v.put("a/b", vec![1]).unwrap();
    assert!(matches!(v.put("a", vec![1]), Err(VfsError::IsDir(_))), "a is a folder");
    assert!(matches!(v.put("a/b/c", vec![1]), Err(VfsError::NotDir(_))), "a/b is a file");
    assert!(matches!(v.mkdir("a/b/c"), Err(VfsError::NotDir(_))));
    assert!(matches!(v.put("/", vec![1]), Err(VfsError::BadPath(_))));
}

#[test]
fn hostile_paths_and_sizes_are_refused() {
    let v = Vfs::new();
    let long = "a/".repeat(3000);
    let deep = "a/".repeat(300) + "f";
    for p in ["../x", "a/../../x", "a\u{0}b", "line\nbreak", long.as_str(), deep.as_str()] {
        assert!(matches!(v.put(p, vec![1]), Err(VfsError::BadPath(_))), "{p:?}");
        assert!(v.get(p).is_none());
        assert!(!v.is_file(p));
    }
    assert!(matches!(v.put("big", vec![0; MAX_FILE_BYTES + 1]), Err(VfsError::TooLarge { .. })));
    v.put("f", vec![0; 100]).unwrap();
    assert!(matches!(v.read("f", 10), Err(VfsError::TooLarge { .. })));
    assert!(v.is_empty() || v.usage() == (1, 100));
}

#[test]
fn entry_count_is_bounded() {
    let v = Vfs::new();
    for i in 0..MAX_ENTRIES {
        v.put(&format!("f{i}"), Vec::new()).unwrap();
    }
    assert!(matches!(v.put("one-more", Vec::new()), Err(VfsError::Full)));
    assert!(matches!(v.mkdir("dir"), Err(VfsError::Full)));
    // Replacing an existing file is still fine.
    v.put("f0", vec![1]).unwrap();
}

#[test]
fn writes_go_to_mounted_folders_and_append() {
    let v = Vfs::new();
    v.mkdir("/proj").unwrap();
    assert!(v.writes_here("/proj/out.txt"));
    v.write("/proj/out.txt", b"one\n".to_vec()).unwrap();
    v.append("/proj/out.txt", b"two\n").unwrap();
    assert_eq!(v.read_text("proj/out.txt", 100).unwrap(), "one\ntwo\n");
    v.append("/proj/new.txt", b"x").unwrap();
    assert_eq!(v.get("proj/new.txt").as_deref().map(Vec::as_slice), Some(&b"x"[..]));
    assert!(v.can_create("/proj/other.txt"));
    assert!(!v.can_create("/proj"), "a folder is not a file to create");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn native_builds_fall_back_to_the_disk() {
    let dir = crate::test_support::TempDir::new("vfs-fallback");
    let disk = dir.path().join("disk.txt");
    std::fs::write(&disk, "on disk").unwrap();
    let path = disk.to_string_lossy().into_owned();
    let v = Vfs::new();
    assert!(v.is_file(&path) && !v.has_file(&path));
    assert_eq!(v.read_text(&path, 100).unwrap(), "on disk");
    // A mounted file of the same path wins.
    v.put(&path, b"mounted".to_vec()).unwrap();
    assert_eq!(v.read_text(&path, 100).unwrap(), "mounted");
    // Writes beside a mounted file stay in the VFS; elsewhere they reach the disk.
    let beside = dir.path().join("beside.txt").to_string_lossy().into_owned();
    v.write(&beside, b"vfs".to_vec()).unwrap();
    assert!(v.has_file(&beside) && !std::path::Path::new(&beside).exists());
    let other = std::env::temp_dir().join(format!("bidcad-vfs-{}.txt", std::process::id()));
    let other_s = other.to_string_lossy().into_owned();
    v.write(&other_s, b"disk".to_vec()).unwrap();
    assert_eq!(std::fs::read(&other).unwrap(), b"disk");
    let _ = std::fs::remove_file(&other);
    assert!(matches!(v.read("/no/such/file/anywhere", 10), Err(VfsError::NotFound(_))));
}
