//! The "what can I say" list: the commands the command key would run in the window in front,
//! and how they are laid out above the pill.
//!
//! The list itself comes from [`PluginRegistry::commands_for`](crate::plugins::PluginRegistry::commands_for),
//! which uses the matcher's own pass, so a line shown here is a command that runs. This module
//! holds the shapes and the layout arithmetic, which have no window to depend on and so can be
//! tested: which rows the short list shows, and how the full list flows into two columns.

/// One piece of what to say for a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpokenPart {
    /// A word to say as written: `open`, `file`.
    Word(String),
    /// A value the speaker supplies, named for what it is: `text`, `number`, `up|down`.
    Value(String),
}

/// One command, as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpokenCommand {
    /// What to say, in order: `go to line <number>` is three words and a value.
    pub parts: Vec<SpokenPart>,
    /// What it does, in the pack's words (the action's label).
    pub does: String,
}

impl SpokenCommand {
    /// The words alone, as they are said: `go to line`. Used for the example on the short
    /// list's last line and in tests.
    pub fn words(&self) -> String {
        self.parts
            .iter()
            .filter_map(|p| match p {
                SpokenPart::Word(w) => Some(w.as_str()),
                SpokenPart::Value(_) => None,
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The whole spoken form with values in angle brackets: `go to line <number>`.
    pub fn spoken(&self) -> String {
        self.parts
            .iter()
            .map(|p| match p {
                SpokenPart::Word(w) => w.clone(),
                SpokenPart::Value(v) => format!("<{v}>"),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// The longest spoken form the short list's example chip has room for.
pub const EXAMPLE_CHARS: usize = 16;

/// Everything the command key would run in one window.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandList {
    /// The app the first group belongs to, as the pill's badge names it ("VS Code").
    pub app: String,
    /// Commands from packs made for this app, in pack order.
    pub here: Vec<SpokenCommand>,
    /// Commands from packs that apply in every app, in pack order.
    pub anywhere: Vec<SpokenCommand>,
}

/// The word that grows the short list into the full one. It is a command only while the list
/// is showing; at any other time it is an ordinary word.
pub const MORE_WORD: &str = "more";

/// Rows in the short list. The box is this tall whatever the app, so it never changes size.
pub const SHORT_ROWS: usize = 6;

/// Lines in each of the full list's two columns, headings included.
pub const FULL_COLUMN_LINES: usize = 13;

/// What the short list shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortList {
    /// Up to [`SHORT_ROWS`] commands: this app's, or the anywhere-commands when the app has
    /// none of its own.
    pub rows: Vec<SpokenCommand>,
    /// True when `rows` are this app's commands; false when they are the anywhere ones.
    pub rows_are_for_app: bool,
    /// One anywhere-command to name on the last line, when `rows` are the app's.
    pub example: Option<SpokenCommand>,
    /// How many commands the short list leaves out (the example counts as shown). Zero means
    /// there is nothing more to see, and the last line does not offer "more".
    pub others: usize,
}

/// One line of the full list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FullLine {
    /// A group's heading and how many commands it has.
    Heading { title: String, count: usize },
    Command(SpokenCommand),
    /// The list was cut here; this many commands are not shown.
    Cut { hidden: usize },
}

impl CommandList {
    pub fn is_empty(&self) -> bool {
        self.here.is_empty() && self.anywhere.is_empty()
    }

    pub fn len(&self) -> usize {
        self.here.len() + self.anywhere.len()
    }

    /// The short list for this window.
    ///
    /// Its example is the first anywhere-command whose whole spoken form is at most
    /// [`EXAMPLE_CHARS`] long; there is none if every one is longer.
    pub fn short(&self) -> ShortList {
        if self.here.is_empty() {
            let rows: Vec<_> = self.anywhere.iter().take(SHORT_ROWS).cloned().collect();
            let others = self.anywhere.len() - rows.len();
            return ShortList {
                rows,
                rows_are_for_app: false,
                example: None,
                others,
            };
        }
        let rows: Vec<_> = self.here.iter().take(SHORT_ROWS).cloned().collect();
        // The example is shown whole, values and all, so it is one that fits its chip: said
        // as shown, it must run.
        let example = self
            .anywhere
            .iter()
            .find(|c| c.spoken().chars().count() <= EXAMPLE_CHARS)
            .cloned();
        let shown = rows.len() + usize::from(example.is_some());
        ShortList {
            rows,
            rows_are_for_app: true,
            example,
            others: self.len() - shown,
        }
    }

    /// The full list as two columns of at most `lines` lines each: this app's group, then the
    /// anywhere group, filling the left column before the right.
    ///
    /// The panel cannot scroll (the pill's window takes no input), so a list too long for both
    /// columns ends in a [`FullLine::Cut`] that says how many are missing. A heading is never
    /// left as the last line of a column with its commands in the next.
    pub fn columns(&self, lines: usize) -> [Vec<FullLine>; 2] {
        let lines = lines.max(2);
        let mut all: Vec<FullLine> = Vec::new();
        for (title, group) in [
            (format!("In {}", self.app), &self.here),
            ("Anywhere".to_string(), &self.anywhere),
        ] {
            if group.is_empty() {
                continue;
            }
            all.push(FullLine::Heading {
                title,
                count: group.len(),
            });
            all.extend(group.iter().cloned().map(FullLine::Command));
        }

        let mut left: Vec<FullLine> = Vec::new();
        let mut right: Vec<FullLine> = Vec::new();
        let mut rest = all.into_iter().peekable();
        while left.len() < lines {
            let Some(line) = rest.peek() else { break };
            // A heading in the last slot would sit apart from its commands.
            if matches!(line, FullLine::Heading { .. }) && left.len() + 1 == lines {
                break;
            }
            left.extend(rest.next());
        }
        while right.len() < lines {
            let Some(line) = rest.next() else { break };
            right.push(line);
        }

        // Whatever is left does not fit. Say so in the last line, which costs one command more.
        let mut hidden = rest.filter(|l| matches!(l, FullLine::Command(_))).count();
        if hidden > 0 {
            if let Some(FullLine::Command(_)) = right.pop() {
                hidden += 1;
            }
            // A heading left with no commands under it goes too.
            while matches!(right.last(), Some(FullLine::Heading { .. })) {
                right.pop();
            }
            right.push(FullLine::Cut { hidden });
        }
        [left, right]
    }
}

/// True if a command-key utterance is the word that asks for the full list: "more", however
/// the speech engine cased or punctuated it ("More.", "more!").
pub fn asks_for_more(utterance: &str) -> bool {
    let said: String = utterance
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect();
    said.trim().eq_ignore_ascii_case(MORE_WORD)
}

/// What the pill's window is asked to draw above the pill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandPanel {
    pub list: CommandList,
    /// False: the short list. True: the full list, after "more".
    pub full: bool,
}

/// Decides whether a hold of the command key has been silent long enough to show the list.
///
/// The levels come from the microphone callback. The start sound plays as recording begins and
/// would count as speech, so the first [`Self::IGNORE_MS`] are not judged. After that, any level
/// at or above [`Self::SPEECH_RMS`] means the speaker has started, and the list stays away for
/// the rest of the hold: it must never appear over someone who is already talking.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SilentHold {
    /// The loudest level heard after the ignored start.
    pub peak: f32,
}

impl SilentHold {
    /// How long the key is held in silence before the list appears.
    pub const OPEN_AFTER_MS: u64 = 600;
    /// The start of a recording that is not judged (the start sound).
    pub const IGNORE_MS: u64 = 200;
    /// A level at or above this is speech. Untuned: chosen above the 0.002 that
    /// `trim_silence` treats as "not silence", below quiet speech on the microphones tried
    /// when the meter was built. The daemon logs the peak so it can be set from real holds.
    pub const SPEECH_RMS: f32 = 0.012;

    /// With the list up and the start sound on, a release whose recording holds less sound
    /// than this is a silent one. Sound is counted in 10 ms frames: the 64 ms start sound
    /// touches at most eight (80 ms), and a 120 ms word, about the shortest there is, at
    /// least eleven. Untuned on real microphones, where a room's echo may lengthen the sound.
    pub const SPOKEN_MS: u64 = 100;

    /// Feeds one level, `at_ms` after recording started.
    pub fn hear(&mut self, at_ms: u64, rms: f32) {
        if at_ms >= Self::IGNORE_MS && rms > self.peak {
            self.peak = rms;
        }
    }

    pub fn heard_speech(&self) -> bool {
        self.peak >= Self::SPEECH_RMS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(words: &str) -> SpokenCommand {
        SpokenCommand {
            parts: words
                .split_whitespace()
                .map(|w| match w.strip_prefix('<').and_then(|w| w.strip_suffix('>')) {
                    Some(v) => SpokenPart::Value(v.to_string()),
                    None => SpokenPart::Word(w.to_string()),
                })
                .collect(),
            does: format!("does {words}"),
        }
    }

    fn list(here: usize, anywhere: usize) -> CommandList {
        CommandList {
            app: "VS Code".to_string(),
            here: (0..here).map(|i| cmd(&format!("here {i}"))).collect(),
            anywhere: (0..anywhere).map(|i| cmd(&format!("any {i} <text>"))).collect(),
        }
    }

    #[test]
    fn the_example_is_a_command_that_fits_whole() {
        let mut l = list(2, 0);
        l.anywhere = vec![cmd("insert todo <text>"), cmd("google <text>"), cmd("pause")];
        // "insert todo" alone runs nothing: it needs its words. The next one fits whole.
        assert_eq!(l.short().example, Some(cmd("google <text>")));
        l.anywhere = vec![cmd("insert a long todo <text>")];
        assert_eq!(l.short().example, None);
        assert_eq!(l.short().others, 1);
    }

    #[test]
    fn a_command_reads_as_words_and_values() {
        let c = cmd("go to line <number>");
        assert_eq!(c.words(), "go to line");
        assert_eq!(c.spoken(), "go to line <number>");
    }

    #[test]
    fn the_short_list_shows_the_apps_commands_and_counts_the_rest() {
        let short = list(4, 19).short();
        assert!(short.rows_are_for_app);
        assert_eq!(short.rows.len(), 4);
        assert_eq!(short.example.as_ref().map(SpokenCommand::spoken).as_deref(), Some("any 0 <text>"));
        // 23 in all; four rows and the example are shown.
        assert_eq!(short.others, 18);
    }

    #[test]
    fn the_short_list_never_grows_past_its_rows() {
        let short = list(9, 2).short();
        assert_eq!(short.rows.len(), SHORT_ROWS);
        // Three of the app's and one anywhere-command are left for "more".
        assert_eq!(short.others, 9 + 2 - SHORT_ROWS - 1);
    }

    #[test]
    fn an_app_with_no_commands_of_its_own_gets_the_anywhere_ones() {
        let short = list(0, 19).short();
        assert!(!short.rows_are_for_app);
        assert_eq!(short.rows.len(), SHORT_ROWS);
        assert_eq!(short.rows[0].words(), "any 0");
        assert_eq!(short.example, None);
        assert_eq!(short.others, 13);
    }

    #[test]
    fn nothing_more_is_offered_when_everything_is_shown() {
        assert_eq!(list(3, 1).short().others, 0);
        assert_eq!(list(0, SHORT_ROWS).short().others, 0);
        assert_eq!(list(0, 0).short().others, 0);
        assert!(list(0, 0).is_empty());
    }

    fn commands(lines: &[FullLine]) -> usize {
        lines.iter().filter(|l| matches!(l, FullLine::Command(_))).count()
    }

    #[test]
    fn the_full_list_fills_the_left_column_first() {
        // Two headings and 23 commands are 25 lines; two columns of 13 hold them all.
        let [left, right] = list(4, 19).columns(FULL_COLUMN_LINES);
        assert_eq!(left.len(), 13);
        assert_eq!(right.len(), 12);
        assert_eq!(left[0], FullLine::Heading { title: "In VS Code".to_string(), count: 4 });
        assert_eq!(left[5], FullLine::Heading { title: "Anywhere".to_string(), count: 19 });
        assert_eq!(commands(&left) + commands(&right), 23);
        assert!(!right.iter().any(|l| matches!(l, FullLine::Cut { .. })));
    }

    #[test]
    fn a_heading_is_not_left_at_the_foot_of_a_column() {
        // The app's group is a heading and 11 commands: 12 lines. "Anywhere" would be the 13th.
        let [left, right] = list(11, 5).columns(FULL_COLUMN_LINES);
        assert_eq!(left.len(), 12);
        assert_eq!(right[0], FullLine::Heading { title: "Anywhere".to_string(), count: 5 });
        assert_eq!(commands(&right), 5);
    }

    #[test]
    fn a_list_too_long_for_both_columns_says_how_many_are_missing() {
        let [left, right] = list(10, 40).columns(FULL_COLUMN_LINES);
        assert_eq!(left.len(), 13);
        assert_eq!(right.len(), 13);
        let shown = commands(&left) + commands(&right);
        assert_eq!(right.last(), Some(&FullLine::Cut { hidden: 50 - shown }));
        // Every line is either shown or counted.
        assert_eq!(shown, 26 - 2 - 1);
    }

    #[test]
    fn an_app_with_no_commands_has_one_group() {
        let [left, right] = list(0, 19).columns(FULL_COLUMN_LINES);
        assert_eq!(left[0], FullLine::Heading { title: "Anywhere".to_string(), count: 19 });
        assert_eq!(commands(&left) + commands(&right), 19);
        let [left, right] = list(0, 0).columns(FULL_COLUMN_LINES);
        assert!(left.is_empty() && right.is_empty());
    }

    #[test]
    fn more_is_recognised_however_it_is_punctuated() {
        for said in ["more", "More.", " more! ", "MORE"] {
            assert!(asks_for_more(said), "{said:?}");
        }
        for said in ["more coffee", "show more", "", "moreover", "no more."] {
            assert!(!asks_for_more(said), "{said:?}");
        }
    }

    #[test]
    fn the_start_sound_is_not_speech_but_a_voice_is() {
        let mut hold = SilentHold::default();
        hold.hear(40, 0.2); // the start sound
        hold.hear(300, 0.004); // room noise
        assert!(!hold.heard_speech());
        hold.hear(450, 0.05);
        assert!(hold.heard_speech());
        // Speech once heard stays heard: the list must not open in a pause between words.
        hold.hear(900, 0.0);
        assert!(hold.heard_speech());
    }
}
