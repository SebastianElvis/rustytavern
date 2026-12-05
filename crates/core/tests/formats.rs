use base64::{Engine, engine::general_purpose::STANDARD};
use rustytavern_core::card::{
    Card, CardDocument, CardVersion, CharacterCard, CharacterData, OptionalField, WorldBook,
    WorldBookDocument,
    worldbook::{EntryId, RecursionDelay},
};
use serde_json::{Value, json};
use std::io::{Cursor, Write};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

#[test]
fn typed_character_formats_retain_every_field() {
    for bytes in [
        include_bytes!("fixtures/full-v2.json").as_slice(),
        include_bytes!("fixtures/full-v3.json").as_slice(),
        include_bytes!("fixtures/legacy.json").as_slice(),
    ] {
        let original: Value = serde_json::from_slice(bytes).unwrap();
        let card = CardDocument::parse_json(bytes).unwrap();
        assert_eq!(serde_json::to_value(&card).unwrap(), original);
        match card {
            CardDocument::Versioned(card) => {
                assert_eq!(card.data.name, "Aster");
                assert!(card.data.extra.contains_key("future_data"));
                let book = card.data.character_book.as_ref().unwrap();
                assert_eq!(
                    book.entries[0].id.as_ref(),
                    Some(&EntryId::Text("harbor-1".into()))
                );
                assert_eq!(
                    book.entries[0].extra["future_entry"]["keep"],
                    json!([false, null, 7])
                );
                if card.version == CardVersion::V3 {
                    assert_eq!(
                        card.data.assets.as_ref().unwrap()[0].uri,
                        "embeded://assets/icon/images/main.png"
                    );
                    assert_eq!(
                        card.data.creator_notes_multilingual.as_ref().unwrap()["ja"],
                        "テスト。"
                    );
                }
            }
            CardDocument::Legacy(card) => {
                assert_eq!(card.extra["future_legacy"]["keep"], Value::Null)
            }
        }
    }
}

#[test]
fn archive_edits_use_the_typed_card_and_preserve_unknown_values() {
    let bytes = include_bytes!("fixtures/full-v3.json");
    let archive = Card::import(bytes).unwrap();
    let mut definition = archive.definition().unwrap();
    definition.data.name = "Beacon".into();
    let edited = archive
        .export_edited(&serde_json::to_value(definition).unwrap())
        .unwrap();
    let imported = Card::import(&edited).unwrap();
    assert_eq!(imported.name(), "Beacon");
    assert_eq!(
        imported.data()["future_data"],
        archive.data()["future_data"]
    );
    assert_eq!(
        imported.data()["character_book"],
        archive.data()["character_book"]
    );
    assert_eq!(archive.export_original(), bytes);
}

#[test]
fn worldbook_formats_preserve_original_bytes_and_structured_fields() {
    for bytes in [
        include_bytes!("fixtures/character-book.json").as_slice(),
        include_bytes!("fixtures/worldbook-v3.json").as_slice(),
        include_bytes!("fixtures/world-info.json").as_slice(),
    ] {
        let archive = WorldBook::import(bytes).unwrap();
        assert_eq!(archive.export_original(), bytes);
        let definition = archive.definition().unwrap();
        assert_eq!(definition.entry_count(), 1);
        assert_eq!(
            serde_json::to_value(&definition).unwrap(),
            archive.document().clone()
        );
        let edited = archive.export_edited(&definition).unwrap();
        assert_eq!(
            WorldBook::import(&edited).unwrap().document(),
            archive.document()
        );
    }
}

#[test]
fn world_info_fields_keep_missing_null_and_value_distinct() {
    let archive = WorldBook::import(include_bytes!("fixtures/world-info.json")).unwrap();
    let WorldBookDocument::SillyTavern(mut book) = archive.definition().unwrap() else {
        panic!("The fixture requires World Info.")
    };
    let entry = book.entries.get_mut("12").unwrap();
    assert!(matches!(entry.scan_depth, OptionalField::Null));
    assert_eq!(entry.uid.as_ref(), Some(&EntryId::Number(12.into())));
    assert_eq!(
        entry.delay_until_recursion.as_ref(),
        Some(&RecursionDelay::Number(0.into()))
    );
    assert_eq!(
        entry.extra.keys().map(String::as_str).collect::<Vec<_>>(),
        ["futureSetting"]
    );
    entry.scan_depth = OptionalField::Value(8.into());
    entry.delay_until_recursion = RecursionDelay::Boolean(true).into();
    entry.display_index = OptionalField::Missing;
    let bytes = archive
        .export_edited(&WorldBookDocument::SillyTavern(book))
        .unwrap();
    let result: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(result["entries"]["12"]["scanDepth"], 8);
    assert_eq!(result["entries"]["12"]["delayUntilRecursion"], true);
    assert!(result["entries"]["12"].get("displayIndex").is_none());
    assert_eq!(result["entries"]["12"]["caseSensitive"], Value::Null);
    assert_eq!(
        result["entries"]["12"]["futureSetting"],
        json!({"retain":null})
    );
}

#[test]
fn format_dispatch_rejects_wrong_kinds_and_invalid_known_field_types() {
    for value in [
        json!({"name":"Book","entries":{}}),
        json!({"spec":"future","name":"Aster","description":"Text"}),
    ] {
        assert!(CardDocument::parse_json(&serde_json::to_vec(&value).unwrap()).is_err());
    }
    assert!(WorldBook::import(include_bytes!("fixtures/full-v3.json")).is_err());
    assert!(WorldBook::import(br#"{"entries":{"0":{"key":"wrong"}}}"#).is_err());
    let mut value: Value = serde_json::from_slice(include_bytes!("fixtures/full-v3.json")).unwrap();
    value["data"]["assets"][0]["uri"] = json!(7);
    assert!(CardDocument::parse_json(&serde_json::to_vec(&value).unwrap()).is_err());
}

#[test]
fn both_format_readers_apply_byte_string_and_depth_limits() {
    let large = vec![b' '; rustytavern_core::card::MAX_JSON_BYTES + 1];
    assert_eq!(
        CardDocument::parse_json(&large).unwrap_err().code,
        "invalid_card_size"
    );
    assert_eq!(
        WorldBook::import(&large).unwrap_err().code,
        "invalid_card_size"
    );
    let value =
        json!({"entries":[],"future":"x".repeat(rustytavern_core::card::MAX_STRING_BYTES+1)});
    assert_eq!(
        WorldBook::import(&serde_json::to_vec(&value).unwrap())
            .unwrap_err()
            .code,
        "invalid_card_size"
    );
    let mut value = json!(null);
    for _ in 0..65 {
        value = json!([value]);
    }
    assert_eq!(
        WorldBook::import(&serde_json::to_vec(&json!({"entries":[],"future":value})).unwrap())
            .unwrap_err()
            .code,
        "invalid_card_depth"
    );
    let entries: serde_json::Map<String, Value> = (0
        ..=rustytavern_core::card::worldbook::MAX_BOOK_ENTRIES)
        .map(|index| (index.to_string(), json!({})))
        .collect();
    assert_eq!(
        WorldBook::import(&serde_json::to_vec(&json!({"entries":entries})).unwrap())
            .unwrap_err()
            .code,
        "invalid_worldbook_size"
    );
}

#[test]
fn new_cards_select_the_version_header_and_group_greetings() {
    for version in [CardVersion::V2, CardVersion::V3] {
        let card = CharacterCard::new(
            version,
            CharacterData {
                name: "Aster".into(),
                ..Default::default()
            },
        );
        let value = serde_json::to_value(card).unwrap();
        assert_eq!(
            value["spec_version"],
            if version == CardVersion::V2 {
                "2.0"
            } else {
                "3.0"
            }
        );
        assert_eq!(
            value["data"].get("group_only_greetings").is_some(),
            version == CardVersion::V3
        );
        assert!(Card::import(&serde_json::to_vec(&value).unwrap()).is_ok());
    }
}

#[test]
fn jpeg_cards_read_the_exif_user_comment() {
    let mut comment = b"ASCII\0\0\0".to_vec();
    comment.extend_from_slice(
        STANDARD
            .encode(include_bytes!("fixtures/full-v2.json"))
            .as_bytes(),
    );
    let bytes = jpeg_with_user_comment(&comment);
    let card = Card::import(&bytes).unwrap();
    assert_eq!(card.format, "jpeg");
    assert_eq!(card.name(), "Aster");
    assert_eq!(card.export_original(), bytes);
}

#[test]
fn jpeg_cards_without_a_user_comment_are_rejected() {
    let bytes = vec![0xFF, 0xD8, 0xFF, 0xD9];
    assert_eq!(
        Card::import(&bytes).unwrap_err().code,
        "missing_card_envelope"
    );
}

#[test]
fn jpeg_cards_with_invalid_base64_are_rejected() {
    let mut comment = b"ASCII\0\0\0".to_vec();
    comment.extend_from_slice(b"not-base64!");
    let bytes = jpeg_with_user_comment(&comment);
    assert_eq!(
        Card::import(&bytes).unwrap_err().code,
        "invalid_card_base64"
    );
}

#[test]
fn png_cards_keep_legacy_assets_after_an_edit() {
    let uri = "__asset:assets/portrait.txt";
    let mut document: Value =
        serde_json::from_slice(include_bytes!("fixtures/full-v3.json")).unwrap();
    document["data"]["assets"][0]["uri"] = json!(uri);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    append_png_chunk(&mut png, b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0, 0, 0]);
    append_png_chunk(
        &mut png,
        b"tEXt",
        format!(
            "ccv3\0{}",
            STANDARD.encode(serde_json::to_vec(&document).unwrap())
        )
        .as_bytes(),
    );
    append_png_chunk(
        &mut png,
        b"tEXt",
        format!(
            "chara-ext-asset_:assets/portrait.txt\0{}",
            STANDARD.encode(b"portrait")
        )
        .as_bytes(),
    );
    append_png_chunk(&mut png, b"tEXt", b"chara-ext-asset_0\0bm90ZQ==");
    // A single gray pixel with PNG filter 0, compressed with zlib.
    append_png_chunk(
        &mut png,
        b"IDAT",
        &[120, 156, 99, 168, 7, 0, 0, 129, 0, 128],
    );
    append_png_chunk(&mut png, b"IEND", b"");

    let card = Card::import(&png).unwrap();
    assert_eq!(card.export_original(), png);
    assert_eq!(card.embedded_asset(uri).unwrap(), b"portrait");
    assert_eq!(card.embedded_asset("__asset:0").unwrap(), b"note");
    assert_eq!(
        card.embedded_asset("__asset:assets/Portrait.txt")
            .unwrap_err()
            .code,
        "invalid_asset_reference"
    );
    assert_eq!(
        card.embedded_asset("embeded://assets/portrait.txt")
            .unwrap_err()
            .code,
        "unsupported_asset_uri"
    );

    document["data"]["name"] = json!("Beacon");
    let edited = Card::import(&card.export_edited(&document).unwrap()).unwrap();
    assert_eq!(edited.name(), "Beacon");
    assert_eq!(edited.data()["assets"][0]["uri"], uri);
    assert_eq!(edited.embedded_asset(uri).unwrap(), b"portrait");
    assert_eq!(edited.embedded_asset("__asset:0").unwrap(), b"note");
}

fn append_png_chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    png.extend_from_slice(&u32::try_from(data.len()).unwrap().to_be_bytes());
    let start = png.len();
    png.extend_from_slice(kind);
    png.extend_from_slice(data);
    png.extend_from_slice(&crc32fast::hash(&png[start..]).to_be_bytes());
}

#[test]
fn jpeg_prefixed_charx_keeps_assets_and_image_after_an_edit() {
    let bytes = jpeg_prefixed_charx();
    let card = Card::import(&bytes).unwrap();
    assert_eq!(card.format, "jpeg_charx");
    assert_eq!(card.selected_envelope.as_deref(), Some("card.json"));
    assert_eq!(card.name(), "Aster");
    assert_eq!(card.export_original(), bytes);
    assert_eq!(
        card.embedded_asset("embeded://assets/icon.txt").unwrap(),
        b"portrait"
    );

    let mut document = card.document.clone();
    document["data"]["name"] = json!("Beacon");
    let edited = card.export_edited(&document).unwrap();
    assert!(edited.starts_with(&bytes[..jpeg_prefix().len()]));
    let imported = Card::import(&edited).unwrap();
    assert_eq!(imported.format, "jpeg_charx");
    assert_eq!(imported.name(), "Beacon");
    assert_eq!(
        imported
            .embedded_asset("embeded://assets/icon.txt")
            .unwrap(),
        b"portrait"
    );
}

#[test]
fn jpeg_prefixed_charx_rejects_broken_image_and_archive() {
    let mut no_end = jpeg_prefix();
    no_end.truncate(no_end.len() - 2);
    no_end.extend_from_slice(b"PK\x03\x04");
    assert_eq!(Card::import(&no_end).unwrap_err().code, "invalid_jpeg");

    let mut bad_zip = jpeg_prefix();
    bad_zip.extend_from_slice(b"PK\x03\x04");
    assert_eq!(Card::import(&bad_zip).unwrap_err().code, "invalid_charx");
}

fn jpeg_prefix() -> Vec<u8> {
    // The APP segment contains an EOI byte sequence. Only the marker after the scan ends the JPEG.
    vec![
        0xFF, 0xD8, 0xFF, 0xE0, 0, 6, 0xFF, 0xD9, 1, 2, 0xFF, 0xDA, 0, 2, 0x23, 0xFF, 0x00, 0x55,
        0xFF, 0xD0, 0xFF, 0xD9,
    ]
}

fn jpeg_prefixed_charx() -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    writer.start_file("card.json", options).unwrap();
    writer
        .write_all(include_bytes!("fixtures/full-v3.json"))
        .unwrap();
    writer.start_file("assets/icon.txt", options).unwrap();
    writer.write_all(b"portrait").unwrap();
    let mut bytes = jpeg_prefix();
    bytes.extend_from_slice(&writer.finish().unwrap().into_inner());
    bytes
}

fn jpeg_with_user_comment(comment: &[u8]) -> Vec<u8> {
    let mut tiff = Vec::new();
    tiff.extend_from_slice(b"II");
    tiff.extend_from_slice(&42u16.to_le_bytes());
    tiff.extend_from_slice(&8u32.to_le_bytes());
    tiff.extend_from_slice(&1u16.to_le_bytes());
    tiff.extend_from_slice(&0x8769u16.to_le_bytes());
    tiff.extend_from_slice(&4u16.to_le_bytes());
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&26u32.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes());
    tiff.extend_from_slice(&1u16.to_le_bytes());
    tiff.extend_from_slice(&0x9286u16.to_le_bytes());
    tiff.extend_from_slice(&7u16.to_le_bytes());
    tiff.extend_from_slice(&(comment.len() as u32).to_le_bytes());
    tiff.extend_from_slice(&44u32.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes());
    assert_eq!(tiff.len(), 44);
    tiff.extend_from_slice(comment);

    let mut app1 = Vec::new();
    app1.extend_from_slice(b"Exif\0\0");
    app1.extend_from_slice(&tiff);
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1];
    jpeg.extend_from_slice(&((app1.len() + 2) as u16).to_be_bytes());
    jpeg.extend_from_slice(&app1);
    jpeg.extend_from_slice(&[0xFF, 0xD9]);
    jpeg
}
