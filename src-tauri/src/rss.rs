use crate::models::{NewsItem, RssFeedConfig};
use reqwest::Client;
use std::time::Duration;

fn build_client() -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36")
        .build()
        .map_err(|e| format!("Errore client HTTP: {e}"))
}

fn strip_cdata(s: &str) -> &str {
    let t = s.trim();
    if let Some(inner) = t.strip_prefix("<![CDATA[") {
        if let Some(end) = inner.strip_suffix("]]>") {
            return end;
        }
    }
    t
}

fn decode_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&#8217;", "’")
        .replace("&#8216;", "‘")
        .replace("&#8220;", "“")
        .replace("&#8221;", "”")
        .replace("&#8230;", "…")
        .replace("&#8211;", "–")
        .replace("&#8212;", "—")
        .replace("&euro;", "€")
        .replace("&agrave;", "à")
        .replace("&egrave;", "è")
        .replace("&eacute;", "é")
        .replace("&igrave;", "ì")
        .replace("&ograve;", "ò")
        .replace("&ugrave;", "ù")
}

fn strip_html_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    let decoded = decode_entities(&out);
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn find_ascii_ci(haystack: &str, needle: &str) -> Option<usize> {
    let hb = haystack.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() { return Some(0); }
    if nb.len() > hb.len() { return None; }
    for i in 0..=(hb.len() - nb.len()) {
        if hb[i..i + nb.len()].eq_ignore_ascii_case(nb) {
            return Some(i);
        }
    }
    None
}

fn find_open_tag(xml: &str, tag: &str) -> Option<usize> {
    let prefix = format!("<{tag}");
    let mut offset = 0;
    while let Some(relative) = find_ascii_ci(&xml[offset..], &prefix) {
        let start = offset + relative;
        offset = start + prefix.len();
        if matches!(xml.as_bytes().get(offset).copied(), Some(b'>' | b'/' | b' ' | b'\n' | b'\r' | b'\t')) {
            return Some(start);
        }
    }
    None
}

fn web_url(value: &str) -> bool {
    reqwest::Url::parse(value)
        .is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some())
}

fn extract_tag_inner(block: &str, tag: &str) -> Option<String> {
    let close = format!("</{tag}>");
    let start_pos = find_open_tag(block, tag)?;
    let after_open = &block[start_pos..];
    let gt = after_open.find('>')?;
    if after_open[..gt].ends_with('/') {
        return None;
    }
    let content_start = &after_open[gt + 1..];
    let close_pos = find_ascii_ci(content_start, &close)?;
    let raw = &content_start[..close_pos];
    let cleaned = strip_cdata(raw).trim();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.to_string())
    }
}

fn extract_attr(fragment: &str, attr: &str) -> Option<String> {
    let needle = format!("{attr}=\"");
    let needle_sq = format!("{attr}='");
    if let Some(pos) = fragment.find(&needle) {
        let rest = &fragment[pos + needle.len()..];
        let end = rest.find('"')?;
        return Some(decode_entities(&rest[..end]));
    }
    if let Some(pos) = fragment.find(&needle_sq) {
        let rest = &fragment[pos + needle_sq.len()..];
        let end = rest.find('\'')?;
        return Some(decode_entities(&rest[..end]));
    }
    None
}

fn extract_image(block: &str) -> Option<String> {
    for tag in ["<media:content", "<media:thumbnail", "<enclosure"] {
        if let Some(idx) = find_ascii_ci(block, tag) {
            let slice = &block[idx..];
            if let Some(end_gt) = slice.find('>') {
                let tag_str = &slice[..=end_gt];
                if let Some(url) = extract_attr(tag_str, "url") {
                    if web_url(&url) {
                        return Some(url);
                    }
                }
            }
        }
    }
    let decoded = decode_entities(block);
    if let Some(idx) = find_ascii_ci(&decoded, "<img") {
        let slice = &decoded[idx..];
        if let Some(end_gt) = slice.find('>') {
            let img_tag = &slice[..=end_gt];
            if let Some(src) = extract_attr(img_tag, "src") {
                if web_url(&src) {
                    return Some(src);
                }
            }
        }
    }
    None
}

fn split_blocks(xml: &str, tag: &str) -> Vec<String> {
    let close = format!("</{tag}>");
    let mut blocks = Vec::new();
    let mut rest = xml;
    while let Some(pos) = find_open_tag(rest, tag) {
        let after = &rest[pos..];
        if let Some(end_pos) = find_ascii_ci(after, &close) {
            let full_end = end_pos + close.len();
            blocks.push(after[..full_end].to_string());
            rest = &after[full_end..];
        } else {
            break;
        }
    }
    blocks
}

fn parse_feed(xml: &str, source_name: &str, feed_id: &str) -> Vec<NewsItem> {
    let mut items = Vec::new();
    let mut blocks = split_blocks(xml, "item");
    if blocks.is_empty() {
        blocks = split_blocks(xml, "entry");
    }

    for (idx, block) in blocks.into_iter().take(12).enumerate() {
        let title_raw = extract_tag_inner(&block, "title").unwrap_or_default();
        let title = strip_html_tags(&title_raw);
        if title.is_empty() {
            continue;
        }

        let link = extract_tag_inner(&block, "link")
            .map(|link| decode_entities(&link))
            .filter(|link| web_url(link))
            .or_else(|| {
                let mut remaining = block.as_str();
                while let Some(pos) = find_open_tag(remaining, "link") {
                    let slice = &remaining[pos..];
                    let end = slice.find('>')?;
                    let tag = &slice[..=end];
                    remaining = &slice[end + 1..];
                    if extract_attr(tag, "rel").is_some_and(|rel| rel != "alternate") {
                        continue;
                    }
                    if let Some(href) = extract_attr(tag, "href").filter(|url| web_url(url)) {
                        return Some(href);
                    }
                }
                None
            })
            .unwrap_or_default();

        let summary_raw = extract_tag_inner(&block, "description")
            .or_else(|| extract_tag_inner(&block, "summary"))
            .or_else(|| extract_tag_inner(&block, "content:encoded"))
            .or_else(|| extract_tag_inner(&block, "content"))
            .unwrap_or_default();
        let summary_clean = strip_html_tags(&summary_raw);
        let summary = if summary_clean.chars().count() > 380 {
            let cut: String = summary_clean.chars().take(377).collect();
            format!("{cut}…")
        } else {
            summary_clean
        };

        let pub_date = extract_tag_inner(&block, "pubDate")
            .or_else(|| extract_tag_inner(&block, "published"))
            .or_else(|| extract_tag_inner(&block, "updated"))
            .unwrap_or_default();

        let image = extract_image(&block);

        items.push(NewsItem {
            id: format!("{feed_id}-{idx}"),
            title,
            summary,
            link,
            image,
            source: source_name.to_string(),
            pub_date,
        });
    }
    items
}

pub async fn fetch_all_feeds(feeds: Vec<RssFeedConfig>) -> Result<Vec<NewsItem>, String> {
    let client = build_client()?;
    let mut all_news = Vec::new();
    for feed in feeds.into_iter().filter(|f| f.enabled && web_url(&f.url)) {
        if let Ok(resp) = client.get(&feed.url).send().await {
            if !resp.status().is_success() {
                continue;
            }
            if let Ok(xml) = resp.text().await {
                let parsed = parse_feed(&xml, &feed.name, &feed.id);
                all_news.extend(parsed);
            }
        }
    }
    Ok(all_news)
}
