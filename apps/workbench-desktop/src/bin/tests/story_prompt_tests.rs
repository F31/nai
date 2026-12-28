use super::*;
use crate::storytelling_skill::{
    Config as StoryConfig, MemoryStoryStore, StoryGenerator, StorySkill,
};

struct PromptFitGenerator {
    chars: usize,
}

impl StoryGenerator for PromptFitGenerator {
    fn outline(
        &mut self,
        _topic: &str,
        _version: u64,
    ) -> std::result::Result<Vec<String>, &'static str> {
        Ok(vec!["第一段".to_owned()])
    }

    fn paragraph(
        &mut self,
        _topic: &str,
        _item: &str,
        _index: usize,
        _version: u64,
    ) -> std::result::Result<Vec<String>, &'static str> {
        Ok((0..STORY_PARAGRAPH_SENTENCE_COUNT)
            .map(|_| "字".repeat(self.chars))
            .collect())
    }
}

#[test]
fn story_paragraph_prompt_range_is_accepted_by_default_gate() {
    let prompt = story_paragraph_prompt();
    assert!(prompt.contains(&format!("{STORY_PARAGRAPH_SENTENCE_COUNT} 句")));
    assert!(prompt.contains(&format!(
        "{} 到 {} 个汉字",
        STORY_PARAGRAPH_SENTENCE_MIN_CHARS, STORY_PARAGRAPH_SENTENCE_MAX_CHARS
    )));
    for (chars, expected_secs) in [
        (STORY_PARAGRAPH_SENTENCE_MIN_CHARS, 20_u32),
        (STORY_PARAGRAPH_SENTENCE_MAX_CHARS, 25_u32),
    ] {
        let mut skill = StorySkill::open(
            StoryConfig::default(),
            PromptFitGenerator { chars },
            MemoryStoryStore::default(),
        )
        .unwrap();
        skill.start_topic("夜航故事", 10).unwrap();
        let paragraph = skill.generate_paragraph(20).unwrap();
        assert_eq!(paragraph.sentences.len(), STORY_PARAGRAPH_SENTENCE_COUNT);
        assert_eq!(paragraph.duration_secs, expected_secs);
    }
}
