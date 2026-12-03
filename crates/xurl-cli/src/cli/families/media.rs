//! The `xr media` family: its clap declarations and help, and the `media subtitles` examples.

use crate::cli::CommonFlags;
use crate::cli::family_help::{Example, Family, Section, Verb};
use clap::Subcommand;
use xdk::api::VideoCategory;

/// The `xr media subtitles` family.
pub mod media_subtitles {
    use super::{Example, Family, Section, Verb};

    /// The family every page below belongs to.
    pub const FAMILY: Family = Family {
        path: "media subtitles",
    };

    /// `xr media subtitles add`.
    pub const ADD: Verb = Verb {
        name: "add",
        example_args: "1585341984679469056 1585341984679469057 --language en --name English",
        text_caption: "Add an English track to a video (text)",
        json_caption: "Add (JSON envelope)",
    };

    /// `xr media subtitles remove`.
    pub const REMOVE: Verb = Verb {
        name: "remove",
        example_args: "1585341984679469056 --language en",
        text_caption: "Remove the English track (text)",
        json_caption: "Remove (JSON envelope)",
    };

    /// The page under `xr media subtitles --help`.
    #[must_use]
    pub fn page() -> String {
        const SECTIONS: &[Section<'static>] = &[
            (
                "Add a track from a subtitle file uploaded with --category subtitles (text)",
                &[Example::text(&ADD)],
            ),
            ("Remove a track, JSON envelope", &[Example::json(&REMOVE)]),
        ];
        FAMILY.page(SECTIONS)
    }
}

/// `xr media` parent help — points to subcommands.
pub(in crate::cli) const MEDIA_HELP: &str = "\
Examples:
  Upload an image:
    xr media upload ./photo.png --media-type image/png --category tweet_image
  Upload a video and wait for processing:
    xr media upload ./clip.mp4 --wait --output json
  Check upload status:
    xr media status 1585341984679469056 --output json
  Read uploads by media key:
    xr media get 3_1146654567674912769 --output json
  Describe an uploaded image for screen readers:
    xr media alt-text 1585341984679469056 \"A dog asleep on a beach towel\"
  Add an English subtitle track to an uploaded video:
    xr media subtitles add 1585341984679469056 1585341984679469057 --language en --name English
";

/// `xr media upload` examples.
const MEDIA_UPLOAD_HELP: &str = "\
Examples:
  Upload an image (text):
    xr media upload ./photo.png --media-type image/png --category tweet_image
  Upload a video and wait for processing, up to 60 seconds (JSON envelope):
    xr media upload ./clip.mp4 --wait --output json
  Wait up to five minutes for a long video:
    xr media upload ./clip.mp4 --wait=300 --output json
  Upload using a specific auth method:
    xr media upload ./photo.png --auth oauth2 --output json
  Skip waiting (returns immediately after FINALIZE):
    xr media upload ./clip.mp4 --wait=false --output json
";

/// `xr media status` examples.
const MEDIA_STATUS_HELP: &str = "\
Examples:
  Check upload status (text):
    xr media status 1585341984679469056
  Check status (JSON envelope):
    xr media status 1585341984679469056 --output json
  Poll until processing completes, up to 60 seconds:
    xr media status 1585341984679469056 --wait --output json
  Resume a wait that timed out, for up to two minutes:
    xr media status 1585341984679469056 --wait=120 --output json
";

/// `xr media get` examples.
const MEDIA_GET_HELP: &str = "\
Examples:
  Read two uploads by media key (text):
    xr media get 3_1146654567674912769 7_1146654567674912770
  Same, JSON envelope:
    xr media get 3_1146654567674912769 7_1146654567674912770 --output json
  A media key is the type and the id joined by an underscore, as a post's media lists it.
";

/// `xr media analytics` examples.
const MEDIA_ANALYTICS_HELP: &str = "\
Examples:
  Views and plays of a video over one day (text):
    xr media analytics 7_1146654567674912770 --start 2026-10-01T00:00:00Z --end 2026-10-02T00:00:00Z
  Per hour, JSON envelope:
    xr media analytics 7_1146654567674912770 --start 2026-10-01T00:00:00Z --end 2026-10-02T00:00:00Z --granularity hourly --output json
";

/// `xr media alt-text` examples.
const MEDIA_ALT_TEXT_HELP: &str = "\
Examples:
  Set the alt text of an uploaded image (text):
    xr media alt-text 1585341984679469056 \"A dog asleep on a beach towel\"
  Same, JSON envelope:
    xr media alt-text 1585341984679469056 \"A dog asleep on a beach towel\" --output json
  Upload, describe, then post the image:
    xr media upload ./dog.png --media-type image/png --category tweet_image
    xr media alt-text <media_id> \"A dog asleep on a beach towel\"
    xr post \"Beach day\" --media-id <media_id>
";

/// How long a media command waits for X to finish processing: `None` does
/// not wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessingWait(pub Option<std::time::Duration>);

/// Reads a `--wait` value: `true` is the default deadline, `false` or `0` is
/// no wait, and a number is that many seconds.
fn parse_processing_wait(value: &str) -> Result<ProcessingWait, String> {
    match value {
        "true" => Ok(ProcessingWait(Some(xdk::api::DEFAULT_PROCESSING_WAIT))),
        "false" | "0" => Ok(ProcessingWait(None)),
        secs => secs
            .parse::<u64>()
            .map(|secs| ProcessingWait(Some(std::time::Duration::from_secs(secs))))
            .map_err(|_| "expected a number of seconds, 'true', or 'false'".to_string()),
    }
}

/// Media subcommands.
#[derive(Subcommand, Debug)]
pub enum MediaCommands {
    /// Upload media file
    #[command(after_help = MEDIA_UPLOAD_HELP)]
    Upload {
        /// File path
        file: String,
        /// Media type (e.g., video/mp4)
        #[arg(long = "media-type", default_value = "video/mp4")]
        media_type: String,
        /// Media category (e.g., `amplify_video`)
        #[arg(long = "category", default_value = "amplify_video")]
        category: String,
        /// Wait for X to finish processing the upload before returning
        ///
        /// On by default, for up to 60 seconds. It applies to a video, and to
        /// any other upload X reports as still processing when it is
        /// finalized, such as an animated GIF; an upload X reports as ready
        /// returns at once. `--wait=<SECS>` waits that long, and
        /// `--wait=false` or `--wait=0` returns after FINALIZE. The value
        /// follows `=`. A wait that reaches its deadline exits 1 with reason
        /// `processing-timeout`; the upload itself is intact, and the error
        /// names the `xr media status` command that resumes the wait. So does
        /// a status read that fails for a 5xx, a network error, or a 429 whose
        /// reset X named, the last under `--wait-on-rate-limit`; after a 401,
        /// or a 429 with no reset, it names that command to run once the
        /// credential works or the window passes.
        #[arg(
            long = "wait",
            value_name = "SECS",
            num_args = 0..=1,
            require_equals = true,
            default_value = "true",
            default_missing_value = "true",
            value_parser = parse_processing_wait,
        )]
        wait: ProcessingWait,
        /// Authentication type
        #[arg(long = "auth")]
        auth_type: Option<String>,
        /// `OAuth2` login to act as, by the name it is stored under: its username, or the
        /// name given to `xr auth oauth2`
        #[arg(short = 'u', long = "username")]
        username: Option<String>,
        /// Trace header
        #[arg(short = 't', long = "trace")]
        trace: bool,
        /// Request headers
        #[arg(short = 'H', long = "header")]
        headers: Vec<String>,
    },
    /// Check media upload status
    #[command(after_help = MEDIA_STATUS_HELP)]
    Status {
        /// Media ID
        media_id: String,
        /// Authentication type
        #[arg(long = "auth")]
        auth_type: Option<String>,
        /// `OAuth2` login to act as, by the name it is stored under: its username, or the
        /// name given to `xr auth oauth2`
        #[arg(short = 'u', long = "username")]
        username: Option<String>,
        /// Wait for X to finish processing instead of reading the status once
        ///
        /// Bare `--wait` or `--wait=true` waits up to 60 seconds, and
        /// `--wait=<SECS>` that long; `--wait=false` or `--wait=0` reads the
        /// status once, which is the default. The value follows `=`. A wait
        /// that reaches its deadline exits 1 with reason `processing-timeout`
        /// and names the command that resumes it for twice as long.
        #[arg(
            short = 'w',
            long = "wait",
            value_name = "SECS",
            num_args = 0..=1,
            require_equals = true,
            default_value = "false",
            default_missing_value = "true",
            value_parser = parse_processing_wait,
        )]
        wait: ProcessingWait,
        /// Trace header
        #[arg(short = 't', long = "trace")]
        trace: bool,
        /// Request headers
        #[arg(short = 'H', long = "header")]
        headers: Vec<String>,
    },
    /// Read 1 to 100 uploads by media key in one request
    #[command(after_help = MEDIA_GET_HELP)]
    Get {
        /// Media keys, such as 3_1146654567674912769, 1 to 100
        #[arg(value_name = "MEDIA_KEY", required = true, num_args = 1..)]
        media_keys: Vec<String>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Report video metrics for your uploads over a time window
    #[command(after_help = MEDIA_ANALYTICS_HELP)]
    Analytics {
        /// Media keys, such as 7_1146654567674912770, 1 to 100
        #[arg(value_name = "MEDIA_KEY", required = true, num_args = 1..)]
        media_keys: Vec<String>,
        /// Start of the window (RFC 3339 with a zone, such as
        /// 2026-10-01T00:00:00Z)
        #[arg(long, value_name = "TIME")]
        start: String,
        /// End of the window (RFC 3339 with a zone); after the start
        #[arg(long, value_name = "TIME")]
        end: String,
        /// Bucket size (X's default is daily)
        #[arg(long, value_parser = ["hourly", "daily", "total"])]
        granularity: Option<String>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Set the alt text shown for an uploaded image or video
    #[command(after_help = MEDIA_ALT_TEXT_HELP)]
    AltText {
        /// Media id from `xr media upload`
        #[arg(value_name = "MEDIA_ID")]
        media_id: String,
        /// Alt text, up to 1000 characters
        #[arg(value_name = "TEXT")]
        text: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Add or remove the subtitle tracks of an uploaded video
    #[command(after_help = media_subtitles::page())]
    Subtitles {
        /// `subtitles` verb to dispatch.
        #[command(subcommand)]
        action: SubtitlesCommands,
    },
}

/// `xr media subtitles` verbs.
#[derive(Subcommand, Debug)]
pub enum SubtitlesCommands {
    /// Add a subtitle track to an uploaded video
    #[command(after_help = media_subtitles::FAMILY.verb_page(&media_subtitles::ADD))]
    Add {
        /// Media id of the video
        #[arg(value_name = "VIDEO_ID")]
        video_id: String,
        /// Media id of the subtitle file, uploaded with `--category subtitles`
        #[arg(value_name = "SUBTITLES_ID")]
        subtitles_id: String,
        /// Two-letter language code of the track (e.g. en)
        #[arg(long = "language", value_name = "CODE")]
        language: String,
        /// Language name viewers pick the track by (e.g. English)
        #[arg(long = "name", value_name = "NAME")]
        display_name: Option<String>,
        /// Category the video was uploaded with
        #[arg(long = "category", value_parser = video_category_parser(), default_value = "amplify_video")]
        category: VideoCategory,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Remove a subtitle track from an uploaded video
    #[command(after_help = media_subtitles::FAMILY.verb_page(&media_subtitles::REMOVE))]
    Remove {
        /// Media id of the video
        #[arg(value_name = "VIDEO_ID")]
        video_id: String,
        /// Two-letter language code of the track to remove (e.g. en)
        #[arg(long = "language", value_name = "CODE")]
        language: String,
        /// Category the video was uploaded with
        #[arg(long = "category", value_parser = video_category_parser(), default_value = "amplify_video")]
        category: VideoCategory,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
}

/// Parses a `--category` for a subtitled video: the possible values are the
/// upload names `VideoCategory::from_upload_name` maps, so the fallible step
/// never fires.
fn video_category_parser() -> impl clap::builder::TypedValueParser<Value = VideoCategory> {
    use clap::builder::TypedValueParser as _;

    clap::builder::PossibleValuesParser::new(VideoCategory::ALL.map(VideoCategory::upload_name))
        .try_map(|name: String| {
            VideoCategory::from_upload_name(&name)
                .ok_or_else(|| format!("unknown category {name:?}"))
        })
}
