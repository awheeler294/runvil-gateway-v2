use super::{embedding, file_type_name, native_context};
use crate::library::gguf::Header;

fn header(architecture: &str) -> Header {
    Header {
        architecture: Some(architecture.to_owned()),
        cls_tensor: Some(false),
        ..Header::default()
    }
}

#[test]
fn s9_16_file_types_follow_llama_cpps_table() {
    assert_eq!(file_type_name(15), Some("Q4_K_M"));
    assert_eq!(file_type_name(0), Some("F32"));
    assert_eq!(file_type_name(38), Some("MXFP4_MOE"));
    assert_eq!(file_type_name(4), None, "a number the table leaves out");
    assert_eq!(file_type_name(u64::MAX), None);
}

#[test]
fn s9_16_native_context_is_the_headers_length_above_zero() {
    let mut known = header("qwen3");
    known.context_length = Some(40_960);
    assert_eq!(native_context(Some(&known)), Some(40_960));
    known.context_length = Some(0);
    assert_eq!(native_context(Some(&known)), None);
    assert_eq!(native_context(None), None);
}

#[test]
fn s9_16_the_pooling_type_decides_first() {
    for (pooling, expected) in [(0, false), (1, true), (2, true), (3, true), (4, false)] {
        let mut read = header("qwen3");
        read.pooling_type = Some(pooling);
        assert_eq!(
            embedding(Some(&read), &["org/reranker-embedding"]),
            expected,
            "{pooling}"
        );
    }
}

#[test]
fn s9_16_reranker_words_and_bert_are_not_embedding_models() {
    assert!(!embedding(
        None,
        &["BAAI/bge-reranker-v2", "bge-reranker.gguf"]
    ));
    assert!(!embedding(Some(&header("bert")), &["org/bge-small"]));
}

#[test]
fn s9_16_embedding_architectures_count_only_without_a_cls_tensor() {
    assert!(embedding(Some(&header("nomic-bert")), &["org/x"]));
    let mut with_cls = header("nomic-bert");
    with_cls.cls_tensor = Some(true);
    assert!(!embedding(Some(&with_cls), &["org/nomic-embed-text"]));
    let mut unread = header("nomic-bert");
    unread.cls_tensor = None;
    assert!(!embedding(Some(&unread), &["org/x"]));
}

#[test]
fn s9_16_otherwise_the_names_decide() {
    assert!(embedding(
        Some(&header("qwen3")),
        &["Qwen/Qwen3-Embedding-0.6B-GGUF"]
    ));
    assert!(!embedding(Some(&header("qwen3")), &["Qwen/Qwen3-4B-GGUF"]));
    let mut named = header("llama");
    named.names = vec!["Org/All-MiniLM-L6".to_owned()];
    assert!(embedding(Some(&named), &[]));
    assert!(embedding(None, &["C:/models/e5-large.gguf"]));
    assert!(
        !embedding(None, &["C:/e5-models/chat.gguf"]),
        "only the last part counts"
    );
}
