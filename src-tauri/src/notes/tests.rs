//! One test set for both stores: note behaviour must not depend on where the notes live.

use super::folder::{FolderStore, file_name};
use super::*;

const H: i64 = 3_600_000;

/// Runs the test against both stores.
fn both(test: impl Fn(&dyn NotesStore)) {
    let c = crate::db::open_memory_for_tests();
    test(&db::DbStore::new(&c));
    let d = tempfile::tempdir().unwrap();
    test(&FolderStore::open(d.path().to_path_buf(), "pc-a").unwrap());
}

fn titles(s: &dyn NotesStore, parent: Option<&str>) -> Vec<String> {
    sorted_children(&s.list().unwrap(), parent)
        .into_iter()
        .map(|n| n.title)
        .collect()
}

#[test]
fn create_nested_folders_and_notes_without_depth_limit() {
    both(|s| {
        let f = s.create(None, FOLDER, "Робота", "", 1).unwrap();
        let n = s.create(Some(&f.id), NOTE, "Мак", "рецепти", 2).unwrap();
        // A note can also have child notes and folders.
        let mut parent = n.id.clone();
        for i in 0..6 {
            parent = s
                .create(
                    Some(&parent),
                    if i % 2 == 0 { NOTE } else { FOLDER },
                    &format!("Рівень {i}"),
                    "",
                    3,
                )
                .unwrap()
                .id;
        }
        let nodes = s.list().unwrap();
        assert_eq!(
            path_of(&nodes, &parent),
            vec![
                "Робота",
                "Мак",
                "Рівень 0",
                "Рівень 1",
                "Рівень 2",
                "Рівень 3",
                "Рівень 4"
            ]
        );
        assert_eq!(s.get(&n.id).unwrap().body, "рецепти");
    });
}

#[test]
fn save_changes_title_and_body() {
    both(|s| {
        let n = s.create(None, NOTE, "Чернетка", "", 1).unwrap();
        let child = s.create(Some(&n.id), NOTE, "Вкладена", "x", 1).unwrap();
        s.save(
            &n.id,
            "Протокол наради\nзайвий рядок",
            "# Підсумки\n- пункт",
            2,
        )
        .unwrap();
        let got = s.get(&n.id).unwrap();
        assert_eq!(
            got.node.title, "Протокол наради",
            "the title is a single line"
        );
        assert_eq!(got.body, "# Підсумки\n- пункт");
        assert_eq!(
            s.get(&child.id).unwrap().body,
            "x",
            "children are not lost on rename"
        );
        assert_eq!(
            s.get(&child.id).unwrap().node.parent_id.as_deref(),
            Some(n.id.as_str())
        );
    });
}

#[test]
fn empty_title_becomes_untitled_and_same_titles_coexist() {
    both(|s| {
        let a = s.create(None, NOTE, "  ", "", 1).unwrap();
        let b = s.create(None, NOTE, "Без назви", "друга", 2).unwrap();
        assert_eq!(a.title, "Без назви");
        assert_eq!(s.get(&b.id).unwrap().body, "друга");
        assert_eq!(titles(s, None).len(), 2);
    });
}

#[test]
fn move_reorders_and_nests() {
    both(|s| {
        let a = s.create(None, NOTE, "А", "", 1).unwrap();
        let b = s.create(None, NOTE, "Б", "", 2).unwrap();
        let c = s.create(None, FOLDER, "В", "", 3).unwrap();
        s.move_to(&c.id, None, 0, 4).unwrap();
        assert_eq!(titles(s, None), vec!["В", "А", "Б"]);
        s.move_to(&a.id, Some(&b.id), 0, 5).unwrap();
        assert_eq!(titles(s, None), vec!["В", "Б"]);
        assert_eq!(titles(s, Some(&b.id)), vec!["А"]);
        s.move_to(&a.id, None, 9, 6).unwrap();
        assert_eq!(
            titles(s, None),
            vec!["В", "Б", "А"],
            "out-of-range index goes to the end"
        );
    });
}

#[test]
fn cannot_move_into_itself_or_descendant() {
    both(|s| {
        let a = s.create(None, FOLDER, "А", "", 1).unwrap();
        let b = s.create(Some(&a.id), NOTE, "Б", "", 2).unwrap();
        assert!(matches!(
            s.move_to(&a.id, Some(&b.id), 0, 3),
            Err(AppError::Invalid(_))
        ));
        assert!(matches!(
            s.move_to(&a.id, Some(&a.id), 0, 3),
            Err(AppError::Invalid(_))
        ));
        assert!(matches!(
            s.move_to(&a.id, Some("немає"), 0, 3),
            Err(AppError::NotFound(_))
        ));
        assert_eq!(titles(s, Some(&a.id)), vec!["Б"], "nothing changed");
    });
}

#[test]
fn icon_and_favorite_are_kept() {
    both(|s| {
        let n = s.create(None, NOTE, "Паролі", "", 1).unwrap();
        s.set_icon(&n.id, "key").unwrap();
        s.set_favorite(&n.id, true).unwrap();
        s.save(&n.id, "Доступи", "", 2).unwrap();
        let got = s.get(&n.id).unwrap().node;
        assert_eq!((got.icon.as_str(), got.favorite), ("key", true));
    });
}

#[test]
fn trash_restore_and_purge() {
    both(|s| {
        let f = s.create(None, FOLDER, "Архів", "", 1).unwrap();
        let n = s.create(Some(&f.id), NOTE, "Старе", "текст", 1).unwrap();
        s.trash(&f.id, 10).unwrap();
        assert!(titles(s, None).is_empty());
        let nodes = s.list().unwrap();
        assert_eq!(
            trash_roots(&nodes)
                .iter()
                .map(|n| n.title.as_str())
                .collect::<Vec<_>>(),
            vec!["Архів"],
            "only the root is in the trash"
        );
        assert!(
            s.search("текст", 10).unwrap().is_empty(),
            "deleted items are not searched"
        );
        s.restore(&f.id, 20).unwrap();
        assert_eq!(titles(s, Some(&f.id)), vec!["Старе"]);
        assert_eq!(s.get(&n.id).unwrap().body, "текст");
        s.trash(&n.id, 30).unwrap();
        s.purge(&n.id).unwrap();
        assert!(s.list().unwrap().iter().all(|x| x.id != n.id));
    });
}

#[test]
fn restore_goes_to_root_when_old_parent_is_gone() {
    both(|s| {
        let f = s.create(None, FOLDER, "Тека", "", 1).unwrap();
        let n = s.create(Some(&f.id), NOTE, "Нотатка", "", 1).unwrap();
        s.trash(&n.id, 10).unwrap();
        s.trash(&f.id, 20).unwrap();
        s.purge(&f.id).unwrap();
        s.restore(&n.id, 30).unwrap();
        assert_eq!(titles(s, None), vec!["Нотатка"]);
    });
}

#[test]
fn old_trash_is_purged_after_30_days() {
    both(|s| {
        let a = s.create(None, NOTE, "Давнє", "", 1).unwrap();
        let b = s.create(None, NOTE, "Свіже", "", 1).unwrap();
        s.trash(&a.id, 0).unwrap();
        s.trash(&b.id, 25 * 24 * H).unwrap();
        assert_eq!(purge_old(s, 31 * 24 * H).unwrap(), 1);
        let left: Vec<String> = s.list().unwrap().into_iter().map(|n| n.title).collect();
        assert_eq!(left, vec!["Свіже"]);
    });
}

#[test]
fn search_finds_by_title_and_body_with_snippet_and_path() {
    both(|s| {
        let f = s.create(None, FOLDER, "Пекарня", "", 1).unwrap();
        s.create(
            Some(&f.id),
            NOTE,
            "Рецепти маку",
            "Шафа 123456, рулет для прикраси вітрини",
            2,
        )
        .unwrap();
        s.create(None, NOTE, "Прикраса", "щотижня", 3).unwrap();
        let hits = s.search("прикрас", 10).unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].title, "Прикраса", "a title match ranks higher");
        let bank = hits.iter().find(|h| h.title == "Рецепти маку").unwrap();
        assert!(bank.snippet.contains("прикраси вітрини"));
        assert_eq!(bank.path, vec!["Пекарня"]);
        assert_eq!(
            s.search("ВІТРИНИ рулет", 10).unwrap().len(),
            1,
            "case-insensitive, all words"
        );
        assert!(s.search("   ", 10).unwrap().is_empty());
        assert!(
            s.search("\"*(", 10).is_ok(),
            "odd characters do not break search"
        );
    });
}

#[test]
fn duplicate_copies_subtree_next_to_original() {
    both(|s| {
        let a = s.create(None, NOTE, "Шаблон", "текст", 1).unwrap();
        s.create(Some(&a.id), NOTE, "Пункт", "1", 2).unwrap();
        s.create(None, NOTE, "Інше", "", 3).unwrap();
        s.set_icon(&a.id, "star").unwrap();
        let copy = duplicate(s, &a.id, 4).unwrap();
        assert_eq!(titles(s, None), vec!["Шаблон", "Шаблон (копія)", "Інше"]);
        assert_eq!(titles(s, Some(&copy.id)), vec!["Пункт"]);
        assert_eq!(s.get(&copy.id).unwrap().node.icon, "star");
    });
}

#[test]
fn copy_all_between_stores_keeps_everything() {
    let c = crate::db::open_memory_for_tests();
    let dbs = db::DbStore::new(&c);
    let f = dbs.create(None, FOLDER, "Робота", "", 1).unwrap();
    let n = dbs.create(Some(&f.id), NOTE, "Мак", "рецепти", 2).unwrap();
    dbs.create(Some(&n.id), NOTE, "Вкладена", "x", 3).unwrap();
    dbs.set_favorite(&n.id, true).unwrap();
    let gone = dbs.create(None, NOTE, "У кошику", "", 4).unwrap();
    dbs.trash(&gone.id, 5).unwrap();

    let d = tempfile::tempdir().unwrap();
    let fs_store = FolderStore::open(d.path().to_path_buf(), "pc-a").unwrap();
    assert_eq!(copy_all(&dbs, &fs_store, "Перенесено", None, 6).unwrap(), 3);
    assert!(d.path().join("Робота").join("Мак.md").exists());
    assert!(
        d.path()
            .join("Робота")
            .join("Мак")
            .join("Вкладена.md")
            .exists()
    );
    let nodes = fs_store.list().unwrap();
    let bank = nodes.iter().find(|x| x.title == "Мак").unwrap();
    assert!(bank.favorite);
    assert_eq!(fs_store.get(&bank.id).unwrap().body, "рецепти");
    assert!(
        !nodes.iter().any(|x| x.title == "У кошику"),
        "the trash is not moved"
    );

    // Back into a non-empty database: as a separate folder, so nothing gets mixed.
    assert_eq!(copy_all(&fs_store, &dbs, "Перенесено", None, 7).unwrap(), 3);
    assert_eq!(titles(&dbs, None), vec!["Робота", "Перенесено"]);
}

#[test]
fn folder_store_writes_plain_markdown_files() {
    let d = tempfile::tempdir().unwrap();
    let s = FolderStore::open(d.path().to_path_buf(), "pc-a").unwrap();
    let f = s.create(None, FOLDER, "Інструкції", "", 1).unwrap();
    let n = s
        .create(Some(&f.id), NOTE, "Випічка: мак/кава?", "# Кроки", 2)
        .unwrap();
    let file = d.path().join("Інструкції").join("Випічка мак кава.md");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "# Кроки");
    assert_eq!(
        s.get(&n.id).unwrap().node.title,
        "Випічка: мак/кава?",
        "the title is as the user typed it"
    );
    s.save(&n.id, "Випічка", "# Кроки\n1. Тісто", 3).unwrap();
    assert!(!file.exists());
    assert_eq!(
        std::fs::read_to_string(d.path().join("Інструкції").join("Випічка.md")).unwrap(),
        "# Кроки\n1. Тісто"
    );
}

#[test]
fn folder_store_picks_up_files_added_changed_and_removed_outside() {
    let d = tempfile::tempdir().unwrap();
    let s = FolderStore::open(d.path().to_path_buf(), "pc-a").unwrap();
    let n = s.create(None, NOTE, "Моя", "1", 1).unwrap();
    std::fs::create_dir_all(d.path().join("З Obsidian").join("Підтека")).unwrap();
    std::fs::write(
        d.path().join("З Obsidian").join("Підтека").join("Ідея.md"),
        "текст ідеї",
    )
    .unwrap();
    std::fs::write(d.path().join("картинка.png"), b"png").unwrap();
    std::fs::write(d.path().join("Моя.md"), "змінено зовні").unwrap();
    let nodes = s.list().unwrap();
    assert_eq!(
        path_of(
            &nodes,
            &nodes.iter().find(|x| x.title == "Ідея").unwrap().id
        ),
        vec!["З Obsidian", "Підтека"]
    );
    assert!(
        !nodes.iter().any(|x| x.title.contains("картинка")),
        "non-.md files do not become notes"
    );
    assert_eq!(s.get(&n.id).unwrap().body, "змінено зовні");
    std::fs::remove_file(d.path().join("Моя.md")).unwrap();
    assert!(!s.list().unwrap().iter().any(|x| x.id == n.id));
}

#[test]
fn folder_store_refuses_missing_folder_and_folder_open_on_another_pc() {
    let d = tempfile::tempdir().unwrap();
    assert!(matches!(
        FolderStore::open(d.path().join("немає"), "pc-a"),
        Err(AppError::NotFound(_))
    ));
    assert!(
        !d.path().join("немає").exists(),
        "the missing folder is not created"
    );
    FolderStore::open(d.path().to_path_buf(), "pc-a").unwrap();
    assert!(matches!(
        FolderStore::open(d.path().to_path_buf(), "pc-b"),
        Err(AppError::Conflict(_))
    ));
    assert!(
        FolderStore::open(d.path().to_path_buf(), "pc-a").is_ok(),
        "the same PC is allowed"
    );
}

#[test]
fn file_names_are_safe_on_windows_and_linux() {
    assert_eq!(file_name("a/b\\c:d*e?f\"g<h>i|j"), "a b c d e f g h i j");
    assert_eq!(file_name("..приховано"), "приховано");
    assert_eq!(file_name("кінець. "), "кінець");
    assert_eq!(file_name("con"), "con_");
    assert_eq!(file_name("COM1"), "COM1_");
    assert_eq!(file_name("   "), "Без назви");
    assert_eq!(file_name(&"я".repeat(300)).chars().count(), 120);
}

#[test]
fn snippet_shows_text_around_match() {
    let body = format!("{} ключове слово {}", "а ".repeat(60), "б ".repeat(60));
    let s = snippet(&body, "КЛЮЧОВЕ");
    assert!(s.starts_with('…') && s.ends_with('…'));
    assert!(s.contains("ключове слово"));
    assert_eq!(snippet("короткий\nтекст", "x"), "короткий текст");
    assert_eq!(
        snippet("## Мак\n- ЯЙЦЯ - 1\n2. Колобок\n> цитата", "x"),
        "Мак ЯЙЦЯ - 1 Колобок цитата",
        "line markers removed, the dash stays"
    );
    assert_eq!(
        snippet("- [ ] Спекти\n- [x] Готово", "x"),
        "Спекти Готово",
        "task checkboxes are markup too"
    );
}

#[test]
fn storage_setting_defaults_to_encrypted() {
    let c = crate::db::open_memory_for_tests();
    assert_eq!(storage(&c), Storage::Db);
    set_storage(
        &c,
        &Storage::Folder {
            path: "/tmp/x".into(),
        },
    )
    .unwrap();
    assert_eq!(
        storage(&c),
        Storage::Folder {
            path: "/tmp/x".into()
        }
    );
}

fn att(
    id: &str,
    kind: &str,
    name: &str,
    url: Option<&str>,
) -> crate::store::attachments::Attachment {
    crate::store::attachments::Attachment {
        id: id.into(),
        message_id: Some(1),
        day: "2026-12-02".into(),
        name: name.into(),
        mime: String::new(),
        size: 0,
        kind: kind.into(),
        url: url.map(Into::into),
        created_at: 0,
    }
}

#[test]
fn message_becomes_note_with_first_line_title_and_attachment_links() {
    let (title, body) = from_message(
        "## **Рецепти** ТІСТА\nШафа 123456",
        &[
            att("a1", "image", "скан.png", None),
            att("a2", "file", "меню.pdf", None),
            att("a3", "link", "сайт", Some("https://example.com")),
        ],
    );
    assert_eq!(title, "Рецепти ТІСТА");
    assert_eq!(
        body,
        "## **Рецепти** ТІСТА\nШафа 123456\n\n![скан.png](att:a1)\n\n[меню.pdf](att:a2)\n\n[сайт](https://example.com)"
    );
    let (title, body) = from_message("", &[att("a1", "file", "рецепт.pdf", None)]);
    assert_eq!(
        (title.as_str(), body.as_str()),
        ("рецепт.pdf", "[рецепт.pdf](att:a1)"),
        "an entry with only a file"
    );
}

// ── Links and tags ───────────────────────────────────────────────────────

use super::links::{
    backlinks, by_tag, parse_links, parse_tags, rename_in, rename_links, resolve, tags,
};

#[test]
fn links_are_parsed_without_alias_heading_and_code() {
    let body = "Див. [[Мак]] і [[Торти#Крем|Крем]], [[ Тека/Випічка.md ]]\n`[[не посилання]]`\n```\n[[і це ні]]\n```\n[[]] [[a\nb]]";
    assert_eq!(parse_links(body), vec!["Мак", "Торти", "Тека/Випічка.md"]);
}

#[test]
fn link_resolves_by_title_file_name_or_path_ignoring_case() {
    both(|s| {
        let a = s.create(None, FOLDER, "Архів", "", 1).unwrap();
        let old = s.create(Some(&a.id), NOTE, "Випічка", "", 2).unwrap();
        let top = s.create(None, NOTE, "Випічка", "", 3).unwrap();
        let q = s.create(None, NOTE, "Що? Як: так", "", 4).unwrap();
        let nodes = s.list().unwrap();
        assert_eq!(
            resolve(&nodes, "випічка").unwrap().id,
            top.id,
            "identical titles — the one closer to the root"
        );
        assert_eq!(
            resolve(&nodes, "Архів/Випічка.md").unwrap().id,
            old.id,
            "the path disambiguates"
        );
        assert_eq!(resolve(&nodes, "Випічка#Підсумки").unwrap().id, top.id);
        assert_eq!(
            resolve(&nodes, &file_name("Що? Як: так")).unwrap().id,
            q.id,
            "a file name from the .md folder also leads to the note"
        );
        assert!(resolve(&nodes, "Немає такої").is_none());
        assert!(
            resolve(&nodes, "Архів").is_none(),
            "a link never leads to a folder"
        );
    });
}

#[test]
fn backlinks_list_notes_linking_here_with_snippet() {
    both(|s| {
        let bank = s.create(None, NOTE, "Мак", "рецепти", 1).unwrap();
        let a = s
            .create(
                None,
                NOTE,
                "Інструкція",
                "Спершу дивись [[мак|рецепти]] перед прикрасою",
                2,
            )
            .unwrap();
        s.create(None, NOTE, "Код", "`[[Мак]]`", 3).unwrap();
        s.create(None, NOTE, "Сама на себе", "", 4).unwrap();
        s.save(&bank.id, "Мак", "[[Мак]] — я", 5).unwrap();
        let trashed = s.create(None, NOTE, "Стара", "[[Мак]]", 6).unwrap();
        s.trash(&trashed.id, 7).unwrap();
        let got = backlinks(s, &bank.id).unwrap();
        assert_eq!(
            got.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(),
            vec![a.id.as_str()]
        );
        assert!(
            got[0].snippet.contains("[[мак|рецепти]]"),
            "{}",
            got[0].snippet
        );
    });
}

#[test]
fn rename_keeps_alias_heading_and_folder_part() {
    let body = "[[Мак]], [[мак|тут]], [[Мак#Рулет]], [[Архів/Мак.md]], [[Маківники]], `[[Мак]]`";
    assert_eq!(
        rename_in(body, "Мак", "Рецепти").unwrap(),
        "[[Рецепти]], [[Рецепти|тут]], [[Рецепти#Рулет]], [[Архів/Рецепти]], [[Маківники]], `[[Мак]]`"
    );
    assert_eq!(rename_in("без посилань", "Мак", "Х"), None);
}

#[test]
fn renaming_a_note_updates_links_in_other_notes() {
    both(|s| {
        let bank = s.create(None, NOTE, "Мак", "", 1).unwrap();
        let a = s
            .create(None, NOTE, "Інструкція", "Див. [[Мак|рецепти]]", 2)
            .unwrap();
        s.save(&bank.id, "Рецепти маку", "", 3).unwrap();
        assert_eq!(rename_links(s, &bank.id, "Мак", 4).unwrap(), 1);
        assert_eq!(s.get(&a.id).unwrap().body, "Див. [[Рецепти маку|рецепти]]");
        assert_eq!(
            s.get(&a.id).unwrap().node.title,
            "Інструкція",
            "the title of the linking note does not change"
        );
    });
}

#[test]
fn renaming_one_of_same_named_notes_leaves_ambiguous_links_alone() {
    both(|s| {
        let x = s.create(None, NOTE, "План", "", 1).unwrap();
        s.create(None, NOTE, "План", "", 2).unwrap();
        let a = s.create(None, NOTE, "Нарада", "[[План]]", 3).unwrap();
        s.save(&x.id, "План на рік", "", 4).unwrap();
        assert_eq!(rename_links(s, &x.id, "План", 5).unwrap(), 0);
        assert_eq!(s.get(&a.id).unwrap().body, "[[План]]");
    });
}

#[test]
fn tags_follow_obsidian_rules() {
    let body = "# Заголовок\n#робота і #Мак/Рулети, (#терміново) #2024 C#sharp a#b #рік2024\n`#код`\n```\n#ні\n```\n#робота";
    assert_eq!(
        parse_tags(body),
        vec!["робота", "мак/рулети", "терміново", "рік2024"]
    );
}

#[test]
fn tags_are_counted_and_nested_tags_found_by_parent() {
    both(|s| {
        let a = s.create(None, NOTE, "А", "#робота/мак", 1).unwrap();
        let b = s.create(None, NOTE, "Б", "#Робота і #особисте", 2).unwrap();
        s.create(None, NOTE, "В", "#роботяга", 3).unwrap();
        let t = tags(s).unwrap();
        assert_eq!(
            t.iter()
                .map(|x| (x.tag.as_str(), x.count))
                .collect::<Vec<_>>(),
            vec![
                ("особисте", 1),
                ("робота", 1),
                ("робота/мак", 1),
                ("роботяга", 1)
            ]
        );
        let ids: Vec<String> = by_tag(s, "#робота")
            .unwrap()
            .into_iter()
            .map(|h| h.id)
            .collect();
        assert_eq!(ids, vec![a.id.clone(), b.id.clone()]);
    });
}

// ── Version history ──────────────────────────────────────────────────────

#[test]
fn history_keeps_previous_text_at_most_once_per_five_minutes() {
    both(|s| {
        let t0 = 1_700_000_000_000;
        let n = s.create(None, NOTE, "План", "перший", t0).unwrap();
        let m = 60_000;
        save_with_history(s, &n.id, "План", "другий", t0 + 6 * m).unwrap();
        save_with_history(s, &n.id, "План", "другий і ще", t0 + 7 * m).unwrap();
        save_with_history(s, &n.id, "План", "другий і ще трохи", t0 + 8 * m).unwrap();
        save_with_history(s, &n.id, "План", "третій", t0 + 20 * m).unwrap();
        let v = s.versions(&n.id).unwrap();
        assert_eq!(
            v.iter().map(|v| v.body.as_str()).collect::<Vec<_>>(),
            vec!["другий і ще трохи", "перший"],
            "newest first, intermediate ones while typing are not kept"
        );
        assert_eq!(v[1].saved_at, t0, "a version carries the time it was saved");
        assert_eq!(s.get(&n.id).unwrap().body, "третій");
    });
}

#[test]
fn unchanged_or_empty_text_makes_no_version() {
    both(|s| {
        let t0 = 1_700_000_000_000;
        let n = s.create(None, NOTE, "Порожня", "", t0).unwrap();
        save_with_history(s, &n.id, "Порожня", "текст", t0 + 10 * 60_000).unwrap();
        save_with_history(s, &n.id, "Нова назва", "текст", t0 + 30 * 60_000).unwrap();
        assert!(s.versions(&n.id).unwrap().is_empty());
    });
}

#[test]
fn restoring_a_version_keeps_current_text_in_history() {
    both(|s| {
        let t0 = 1_700_000_000_000;
        let n = s.create(None, NOTE, "Протокол", "старий", t0).unwrap();
        save_with_history(s, &n.id, "Протокол v2", "новий", t0 + 10 * 60_000).unwrap();
        let old = s.versions(&n.id).unwrap()[0].saved_at;
        restore_version(s, &n.id, old, t0 + 11 * 60_000).unwrap();
        let got = s.get(&n.id).unwrap();
        assert_eq!(
            (got.node.title.as_str(), got.body.as_str()),
            ("Протокол", "старий")
        );
        assert!(
            s.versions(&n.id)
                .unwrap()
                .iter()
                .any(|v| v.body == "новий" && v.title == "Протокол v2")
        );
        assert!(matches!(
            restore_version(s, &n.id, 12345, 1),
            Err(AppError::NotFound(_))
        ));
    });
}

#[test]
fn history_is_capped_and_removed_with_the_note() {
    both(|s| {
        let n = s.create(None, NOTE, "Багато", "x", 0).unwrap();
        for i in 0..(MAX_VERSIONS as i64 + 5) {
            s.add_version(&n.id, "Багато", &format!("v{i}"), i + 1)
                .unwrap();
        }
        let v = s.versions(&n.id).unwrap();
        assert_eq!(v.len(), MAX_VERSIONS);
        assert_eq!(
            v[0].body,
            format!("v{}", MAX_VERSIONS + 4),
            "the newest are kept"
        );
        s.trash(&n.id, 1).unwrap();
        s.purge(&n.id).unwrap();
        assert!(s.versions(&n.id).unwrap().is_empty());
    });
}

#[test]
fn notes_folder_from_timetracker_keeps_icons_and_order() {
    let d = tempfile::tempdir().unwrap();
    {
        let s = FolderStore::open(d.path().to_path_buf(), "pc-a").unwrap();
        let n = s.create(None, NOTE, "Мак", "", 1).unwrap();
        s.set_icon(&n.id, "landmark").unwrap();
    }
    // TimeTracker, the app's former name, called its service folder `.timetracker`.
    std::fs::rename(
        d.path().join(".workflowice"),
        d.path().join(crate::legacy::LEGACY_NOTES_META),
    )
    .unwrap();
    let s = FolderStore::open(d.path().to_path_buf(), "pc-a").unwrap();
    assert_eq!(s.list().unwrap()[0].icon, "landmark");
    assert!(!d.path().join(crate::legacy::LEGACY_NOTES_META).exists());
}
