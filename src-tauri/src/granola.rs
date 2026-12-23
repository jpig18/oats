//! Granola's MCP tools as typed calls. Listings come back as XML-like text and
//! some tools answer in JSON, so parsing is tolerant and tested on samples.

use crate::{
    mcp::Client,
    store::{Recording, Source},
};
use anyhow::{Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::HashMap, sync::LazyLock};

#[derive(Debug, Default, Serialize, PartialEq)]
pub struct Meeting {
    pub id: String,
    pub title: String,
    pub meeting_at: String,
    pub ends_at: Option<String>,
    pub participants: Vec<String>,
    pub participants_omitted: usize,
    pub captured_by_me: bool,
    pub in_workspace: bool,
}

#[derive(Debug, Default, Serialize)]
pub struct MeetingList {
    pub upcoming: Vec<Meeting>,
    pub past: Vec<Meeting>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct MeetingDetail {
    #[serde(flatten)]
    pub meeting: Meeting,
    pub url: Option<String>,
    pub summary: String,
    pub private_notes: String,
}

#[derive(Debug, Serialize)]
pub struct TranscriptPage {
    pub text: String,
    pub next_offset: Option<u64>,
    /// Why there is no transcript, in Granola's own code.
    pub unavailable: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Account {
    pub email: String,
    pub workspace: String,
    /// Whether this plan lets Oats create notes and read transcripts.
    pub can_create: bool,
    pub can_read_transcripts: bool,
}

// --- parsing ---------------------------------------------------------------

/// `<name a="1" b="2">`; quoted values may contain `>`.
fn tag(name: &str) -> Regex {
    Regex::new(&format!(r#"<{name}((?:\s+[A-Za-z_]+="[^"]*")*)\s*/?>"#)).unwrap()
}

static UPCOMING: LazyLock<Regex> = LazyLock::new(|| tag("upcoming_meeting"));
static MEETING: LazyLock<Regex> = LazyLock::new(|| tag("meeting"));
static PAGINATION: LazyLock<Regex> = LazyLock::new(|| tag("pagination"));
static PARTICIPANTS: LazyLock<Regex> = LazyLock::new(|| tag("known_participants"));
static ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"([A-Za-z_]+)="([^"]*)""#).unwrap());

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&apos;", "'").replace("&amp;", "&")
}

fn attrs(s: &str) -> HashMap<String, String> {
    ATTR.captures_iter(s).map(|c| (c[1].to_string(), unescape(&c[2]))).collect()
}

/// Text between the first `<name …>` and the last `</name>`.
fn element(text: &str, name: &str) -> Option<String> {
    let open = tag(name).find(text)?;
    let rest = &text[open.end()..];
    Some(unescape(rest[..rest.rfind(&format!("</{name}>"))?].trim()))
}

fn meeting(attr_text: &str, body: &str) -> Meeting {
    let mut a = attrs(attr_text);
    let omitted = PARTICIPANTS
        .captures(body)
        .and_then(|c| attrs(&c[1]).get("omitted").and_then(|v| v.parse().ok()))
        .unwrap_or(0);
    Meeting {
        id: a.remove("id").unwrap_or_default(),
        title: a.remove("title").filter(|t| !t.is_empty()).unwrap_or_else(|| "Untitled".into()),
        meeting_at: a.remove("meeting_at").or_else(|| a.remove("created_at")).unwrap_or_default(),
        ends_at: a.remove("ends_at"),
        participants: element(body, "known_participants").map(|p| split_people(&p)).unwrap_or_default(),
        participants_omitted: omitted,
        // Listings leave this out when it's true.
        captured_by_me: a.get("captured_by_me").is_none_or(|v| v == "true"),
        in_workspace: a.get("is_workspace_visible").is_some_and(|v| v == "true"),
    }
}

/// People are comma separated, but "Last, First (mail)" has commas too. Each
/// person ends with "(email)", so split there and fall back to plain commas.
fn split_people(text: &str) -> Vec<String> {
    static PERSON: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^()]*(?:\(note creator\)[^()]*)?\([^()\s]+@[^()\s]+\)").unwrap());
    let mut people: Vec<String> = Vec::new();
    let mut end = 0;
    for m in PERSON.find_iter(text) {
        people.push(m.as_str().into());
        end = m.end();
    }
    people.extend(text[end..].split(',').map(String::from));
    people
        .into_iter()
        .map(|p| p.trim_matches(|c: char| c == ',' || c.is_whitespace()).replace(" (note creator)", ""))
        .filter(|p| !p.is_empty())
        .collect()
}

fn parse_list(text: &str) -> MeetingList {
    let each = |re: &Regex| {
        let tags: Vec<_> = re.captures_iter(text).collect();
        (0..tags.len())
            .map(|i| {
                let end = tags.get(i + 1).map_or(text.len(), |n| n.get(0).unwrap().start());
                meeting(&tags[i][1], &text[tags[i].get(0).unwrap().end()..end])
            })
            .filter(|m| !m.id.is_empty())
            .collect()
    };
    MeetingList {
        upcoming: each(&UPCOMING),
        past: each(&MEETING),
        next_cursor: PAGINATION.captures(text).and_then(|c| attrs(&c[1]).remove("next_cursor")),
    }
}

fn parse_detail(text: &str) -> Option<MeetingDetail> {
    let open = MEETING.captures(text)?;
    let body = &text[open.get(0)?.end()..];
    Some(MeetingDetail {
        meeting: meeting(&open[1], body),
        url: attrs(&open[1]).remove("url"),
        summary: element(body, "summary").unwrap_or_default(),
        private_notes: element(body, "private_notes").unwrap_or_default(),
    })
}

/// One value from an answer whether it's JSON or tagged text.
fn field(text: &str, key: &str) -> Option<String> {
    if let Ok(value) = serde_json::from_str::<Value>(text.trim()) {
        return find_key(&value, key);
    }
    let re = Regex::new(&format!(r#"\b{key}(?:="([^"]+)"|>([^<]+)<|:\s*(\S+))"#)).ok()?;
    let c = re.captures(text)?;
    (1..=3).find_map(|i| c.get(i)).map(|m| unescape(m.as_str().trim()))
}

fn find_key(value: &Value, key: &str) -> Option<String> {
    match value {
        Value::Object(map) => {
            map.get(key).and_then(Value::as_str).map(String::from).or_else(|| map.values().find_map(|v| find_key(v, key)))
        }
        Value::Array(items) => items.iter().find_map(|v| find_key(v, key)),
        _ => None,
    }
}

// --- calls -----------------------------------------------------------------

pub async fn account(client: &Client) -> Result<Account> {
    let info: Value = serde_json::from_str(&client.tool("get_account_info", json!({})).await?)
        .context("Granola sent an unexpected account answer")?;
    let tools = client.tool_names().await?;
    let has = |name: &str| tools.iter().any(|t| t == name);
    Ok(Account {
        email: info["email"].as_str().unwrap_or_default().into(),
        workspace: info["active_workspace"]["display_name"].as_str().unwrap_or_default().into(),
        can_create: has("create_meeting_note_from_transcript"),
        can_read_transcripts: has("get_meeting_transcript"),
    })
}

/// Which notes a list shows, matching the sidebar.
#[derive(Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "lowercase")]
pub enum Scope {
    Home,
    Mine,
    Team,
    Folder(String),
}

pub async fn list(client: &Client, scope: Scope, query: Option<&str>, cursor: Option<&str>) -> Result<MeetingList> {
    if let Some(cursor) = cursor {
        // The cursor carries the first page's filters.
        return Ok(parse_list(&client.tool("search_meetings", json!({ "cursor": cursor })).await?));
    }
    let day = |offset: i64| (chrono::Local::now() + chrono::Duration::days(offset)).format("%Y-%m-%d").to_string();
    let mut args = json!({ "limit": 40, "max_participants": 4 });
    if let Some(query) = query {
        args["query"] = json!(query);
        args["from_date"] = json!("2020-01-01");
    } else {
        match scope {
            Scope::Home => {
                args["from_date"] = json!(day(-60));
                args["to_date"] = json!(day(3));
            }
            Scope::Mine => {
                args["captured_by_me_only"] = json!(true);
                args["from_date"] = json!(day(-365));
            }
            Scope::Team => {
                args["workspace_only"] = json!(true);
                args["from_date"] = json!(day(-60));
            }
            // A folder has no date limit of its own.
            Scope::Folder(id) => args["folder_id"] = json!(id),
        }
    }
    Ok(parse_list(&client.tool("search_meetings", args).await?))
}

#[derive(Debug, Serialize)]
pub struct Folder {
    id: String,
    title: String,
    parent: Option<String>,
    shared: bool,
}

pub async fn folders(client: &Client) -> Result<Vec<Folder>> {
    let text = client.tool("list_meeting_folders", json!({ "limit": 100 })).await?;
    let answer: Value = serde_json::from_str(&text).context("Granola sent an unexpected folder answer")?;
    Ok(parse_folders(&answer))
}

fn parse_folders(answer: &Value) -> Vec<Folder> {
    let items = answer.as_array().or_else(|| answer["folders"].as_array());
    items
        .into_iter()
        .flatten()
        .filter_map(|f| {
            Some(Folder {
                id: f["id"].as_str()?.into(),
                title: f["title"].as_str()?.into(),
                parent: f["parent_folder_id"].as_str().map(String::from),
                shared: f["visibility"].as_str().is_some_and(|v| v != "private"),
            })
        })
        .collect()
}

/// Granola Chat: a question answered from the user's meetings. The tool is
/// documented as callable though it isn't in the server's tool list.
pub async fn ask(client: &Client, question: &str) -> Result<String> {
    client.tool("query_granola_meetings", json!({ "query": question })).await
}

pub async fn detail(client: &Client, id: &str) -> Result<MeetingDetail> {
    let text = client.tool("get_meetings", json!({ "meeting_ids": [id], "attachments": "none" })).await?;
    parse_detail(&text).context("Granola couldn't find that meeting")
}

pub async fn transcript(client: &Client, id: &str, offset: u64) -> Result<TranscriptPage> {
    let args = json!({ "meeting_id": id, "offset": offset, "include_timestamps": true });
    let text = client.tool("get_meeting_transcript", args).await?;
    let v: Value = serde_json::from_str(&text).context("Granola sent an unexpected transcript answer")?;
    Ok(TranscriptPage {
        text: v["transcript"].as_str().unwrap_or_default().into(),
        next_offset: v["next_offset"].as_u64(),
        unavailable: v["transcript_unavailable"].as_str().map(String::from),
    })
}

const PART_CHARS: usize = 90_000;
const NOTE_CHARS: usize = 15_000;

fn clock(ms: u64) -> String {
    let s = ms / 1000;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// The transcript in the format Granola imports, split where the time changes
/// (a rule of its multi-part uploads).
fn transcript_parts(recording: &Recording, limit: usize) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut size = 0;
    let mut last_time = String::new();
    for segment in &recording.segments {
        let who = if segment.source == Source::Mic { "Me" } else { "Them" };
        let time = clock(segment.start_ms);
        let line = format!("{who} [{time}]: {}\n", segment.text.replace(['\r', '\n'], " "));
        let chars = line.chars().count();
        if size > 0 && size + chars > limit && time != last_time {
            parts.push(String::new());
            size = 0;
        }
        parts.last_mut().unwrap().push_str(&line);
        size += chars;
        last_time = time;
    }
    parts.retain(|p| !p.is_empty());
    parts
}

fn split_notes(notes: &str, limit: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    for line in notes.trim().split_inclusive('\n') {
        let mut rest: Vec<char> = line.chars().collect();
        while !rest.is_empty() {
            let used = out.last().unwrap().chars().count();
            if used > 0 && used + rest.len() > limit {
                out.push(String::new());
                continue;
            }
            let take = rest.len().min(limit);
            out.last_mut().unwrap().extend(rest.drain(..take));
        }
    }
    out.retain(|p| !p.trim().is_empty());
    out
}

/// Create the Granola note. Every finished step is saved through `checkpoint`,
/// so calling this again after a failure continues where it stopped.
pub async fn upload(client: &Client, rec: &mut Recording, checkpoint: impl Fn(&Recording)) -> Result<()> {
    if rec.upload.meeting_id.is_none() {
        let parts = transcript_parts(rec, PART_CHARS);
        if parts.is_empty() {
            anyhow::bail!("No speech was heard, so there's no transcript to send.");
        }
        for (i, part) in parts.iter().enumerate().skip(rec.upload.parts_done) {
            let last = i + 1 == parts.len();
            let mut args = json!({ "transcript": part });
            let stamp = |t: &chrono::DateTime<chrono::FixedOffset>| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
            if i == 0 {
                args["title"] = json!(rec.title);
                args["meeting_started_at"] = json!(stamp(&rec.started_at));
                args["source"] = json!({ "app": "rusty-oats", "meeting_id": rec.id });
                args["transcript_type"] = json!("meeting");
            } else {
                args["upload_id"] = json!(rec.upload.upload_id.as_ref().context("The upload lost its place")?);
            }
            if last {
                // Granola wants an end after the start, even at whole seconds.
                if let Some(end) = rec.ended_at.filter(|end| (*end - rec.started_at).num_seconds() > 0) {
                    args["meeting_ended_at"] = json!(stamp(&end));
                }
            } else {
                args["more_parts"] = json!(true);
            }
            let answer = client.tool("create_meeting_note_from_transcript", args).await?;
            if let Some(id) = field(&answer, "upload_id") {
                rec.upload.upload_id = Some(id);
            }
            if let Some(url) = field(&answer, "url") {
                rec.upload.url = Some(url);
            }
            if last {
                rec.upload.meeting_id =
                    Some(field(&answer, "meeting_id").context("Granola didn't confirm the new note. Check Granola before retrying.")?);
            }
            rec.upload.parts_done = i + 1;
            checkpoint(rec);
        }
    }

    let meeting_id = rec.upload.meeting_id.clone().context("The upload has no meeting")?;
    if !rec.upload.notes_sent {
        let chunks = split_notes(&rec.notes, NOTE_CHARS);
        if !chunks.is_empty() {
            let operations: Vec<Value> = chunks.iter().map(|c| json!({ "op": "append", "text": c })).collect();
            // "notes" (not the default "prep") is what lets the summary use them.
            let args = json!({ "meeting_id": meeting_id, "purpose": "notes", "operations": operations });
            client.tool("update_private_notes", args).await?;
        }
        rec.upload.notes_sent = true;
        checkpoint(rec);
        if !chunks.is_empty() {
            // The first summary started before the notes arrived. It's still a valid
            // summary, so failing to refresh it doesn't fail the upload.
            if let Err(e) = client.tool("generate_summary", json!({ "meeting_id": meeting_id })).await {
                log::warn!("couldn't refresh the summary with the notes: {e:#}");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Segment;

    const LIST: &str = r#"<pagination has_more="true" total_count="11" next_cursor="abc" />
<upcoming_meetings count="1">
Calendar meetings that haven't ended yet.
<upcoming_meeting id="evt_1" title="Dinner &amp; planning" meeting_at="2026-01-02T20:30:00-05:00" ends_at="2026-01-02T21:30:00-05:00" organizer="a@example.com">
</upcoming_meeting>
</upcoming_meetings>
<meetings_data connected_user_email="a@example.com" count="2">
<meeting id="not_1" title="Ops > Sales sync" meeting_at="2026-01-02T09:00:00-05:00" created_at="2026-01-02T09:00:06-05:00" captured_by_me="false">
<known_participants total="5" omitted="2">
Ada Byron (note creator) from Example (ada@example.com), Hopper,Grace M. (grace@example.org), Turing,Alan (alan@example.org)
</known_participants>
</meeting>

<meeting id="not_2" title="Phone call" meeting_at="2026-01-01T14:17:47-05:00" folder_ids="">
</meeting>
</meetings_data>"#;

    #[test]
    fn lists() {
        let list = parse_list(LIST);
        assert_eq!(list.next_cursor.as_deref(), Some("abc"));
        assert_eq!(list.upcoming.len(), 1);
        assert_eq!(list.upcoming[0].title, "Dinner & planning");
        assert_eq!(list.past.len(), 2);
        let m = &list.past[0];
        assert_eq!(m.title, "Ops > Sales sync");
        assert!(!m.captured_by_me && list.past[1].captured_by_me);
        assert_eq!(m.participants_omitted, 2);
        assert_eq!(
            m.participants,
            ["Ada Byron from Example (ada@example.com)", "Hopper,Grace M. (grace@example.org)", "Turing,Alan (alan@example.org)"]
        );
        assert!(list.past[1].participants.is_empty());
    }

    #[test]
    fn details() {
        let text = r#"<meetings_data count="1"><meeting id="not_1" title="T" meeting_at="2026-01-02T09:00:00-05:00" url="https://notes.granola.ai/d/not_1">
<private_notes status="not_included" />
<summary>
### Plan

- Use `<summary>` tags &amp; more
</summary>
<transcript available="true">x</transcript></meeting></meetings_data>"#;
        let d = parse_detail(text).unwrap();
        assert_eq!(d.summary, "### Plan\n\n- Use `<summary>` tags & more");
        assert_eq!(d.private_notes, "");
        assert_eq!(d.url.as_deref(), Some("https://notes.granola.ai/d/not_1"));
    }

    #[test]
    fn fields_from_json_or_text() {
        assert_eq!(field(r#"{"note":{"meeting_id":"not_9"}}"#, "meeting_id").as_deref(), Some("not_9"));
        assert_eq!(field(r#"<note meeting_id="not_9" />"#, "meeting_id").as_deref(), Some("not_9"));
        assert_eq!(field("<meeting_id>not_9</meeting_id>", "meeting_id").as_deref(), Some("not_9"));
        assert_eq!(field("meeting_id: not_9\nurl: https://x/y", "url").as_deref(), Some("https://x/y"));
        assert_eq!(field("nothing", "url"), None);
    }

    fn recording(lines: &[(Source, u64, &str)]) -> Recording {
        let mut rec = Recording::new("T".into());
        rec.segments = lines
            .iter()
            .enumerate()
            .map(|(i, (source, start_ms, text))| Segment {
                id: i as u64,
                source: *source,
                start_ms: *start_ms,
                end_ms: start_ms + 1000,
                text: text.to_string(),
            })
            .collect();
        rec
    }

    #[test]
    fn transcript_format_and_parts() {
        let rec = recording(&[(Source::Mic, 1_000, "Hi\nall"), (Source::System, 3_723_000, "Hello")]);
        assert_eq!(transcript_parts(&rec, 1000), ["Me [00:00:01]: Hi all\nThem [01:02:03]: Hello\n"]);
        assert_eq!(transcript_parts(&rec, 10).len(), 2);
        // Lines sharing a time stay together even over the limit.
        let rec = recording(&[(Source::Mic, 1_000, "a"), (Source::System, 1_400, "b"), (Source::Mic, 2_000, "c")]);
        assert_eq!(transcript_parts(&rec, 10).len(), 2);
        assert!(transcript_parts(&recording(&[]), 10).is_empty());
    }

    #[test]
    fn notes_are_split_without_loss() {
        let notes = format!("intro\n{}\nend", "é".repeat(25));
        let parts = split_notes(&notes, 10);
        assert!(parts.iter().all(|p| p.chars().count() <= 10));
        assert_eq!(parts.concat(), notes);
        assert!(split_notes("  \n", 10).is_empty());
    }
}
