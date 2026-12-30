use crate::models::ArtworkOverride;
use reqwest::Client;
use serde_json::Value;
use std::time::Duration;

fn build_client() -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) NexusLauncher/1.0")
        .build()
        .map_err(|e| format!("Errore client HTTP: {e}"))
}

async fn find_steam_id(client: &Client, title: &str) -> Result<Option<u64>, String> {
    let target = normalized_title(title);
    if target.is_empty() {
        return Ok(None);
    }
    let json: Value = client
        .get("https://store.steampowered.com/api/storesearch/")
        .query(&[("term", title.trim()), ("l", "italian"), ("cc", "IT")])
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("Ricerca Steam fallita: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Risposta ricerca Steam non valida: {e}"))?;

    let Some(items) = json.get("items").and_then(Value::as_array) else {
        return Ok(None);
    };
    Ok(items.iter().find_map(|item| {
        let name = item.get("name")?.as_str()?;
        (normalized_title(name) == target).then(|| item.get("id")?.as_u64()).flatten()
    }))
}

fn normalized_title(title: &str) -> String {
    title.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn cdn_image(value: Option<&Value>, domain: &str) -> Option<reqwest::Url> {
    let url = reqwest::Url::parse(value?.as_str()?).ok()?;
    let host = url.host_str()?;
    (url.scheme() == "https" && (host == domain || host.ends_with(&format!(".{domain}")))).then_some(url)
}

async fn steam_artwork(client: &Client, id: u64) -> Result<Option<ArtworkOverride>, String> {
    let app_id = id.to_string();
    let response: Value = client.get("https://store.steampowered.com/api/appdetails")
        .query(&[("appids", app_id.as_str()), ("filters", "basic")])
        .send().await.and_then(reqwest::Response::error_for_status)
        .map_err(|error| error.to_string())?.json().await.map_err(|error| error.to_string())?;
    let data = &response[&app_id]["data"];
    let cover = cdn_image(data.get("header_image"), "steamstatic.com")
        .or_else(|| cdn_image(data.get("capsule_image"), "steamstatic.com"));
    let Some(cover) = cover else { return Ok(None) };
    let hero_url = steam_hero(client, id).await;
    Ok(Some(ArtworkOverride { cover_url: Some(cover.to_string()), hero_url, steam_app_id: Some(app_id), ..ArtworkOverride::default() }))
}

async fn steam_hero(client: &Client, id: u64) -> Option<String> {
    let query = serde_json::json!({
        "ids": [{"appid": id}], "context": {"language": "italian", "country_code": "IT"},
        "data_request": {"include_assets": true},
    }).to_string();
    let response: Value = client.get("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/")
        .query(&[("input_json", query)])
        .send().await.ok()?.error_for_status().ok()?.json().await.ok()?;
    let assets = response.pointer("/response/store_items/0/assets")?;
    let format = assets["asset_url_format"].as_str()?;
    let hero = assets["library_hero_2x"].as_str().or_else(|| assets["library_hero"].as_str())?;
    let asset = format.replace("${FILENAME}", hero);
    let url = reqwest::Url::parse(&format!("https://shared.akamai.steamstatic.com/store_item_assets/{asset}")).ok()?;
    (url.host_str() == Some("shared.akamai.steamstatic.com")).then(|| url.to_string())
}

async fn microsoft_artwork(client: &Client, id: &str) -> Result<Option<ArtworkOverride>, String> {
    let response: Value = client.get("https://displaycatalog.mp.microsoft.com/v7.0/products")
        .query(&[("bigIds", id), ("market", "IT"), ("languages", "it-it")])
        .send().await.and_then(reqwest::Response::error_for_status)
        .map_err(|error| error.to_string())?.json().await.map_err(|error| error.to_string())?;
    let Some(images) = response.pointer("/Products/0/LocalizedProperties/0/Images").and_then(Value::as_array) else { return Ok(None) };
    let best = |purposes: &[&str], min_width: u64| {
        purposes.iter().find_map(|purpose| {
            images.iter().filter(|image| image["ImagePurpose"].as_str() == Some(*purpose))
                .filter_map(|image| {
                    let width = image["Width"].as_u64()?;
                    let height = image["Height"].as_u64()?;
                    if width < min_width || width.saturating_mul(10) < height.saturating_mul(12) {
                        return None;
                    }
                    let uri = image["Uri"].as_str()?;
                    let url = if uri.starts_with("//") { format!("https:{uri}") } else { uri.to_owned() };
                    let url = cdn_image(Some(&Value::String(url)), "s-microsoft.com")?;
                    Some((width, url))
                }).max_by_key(|(width, _)| *width).map(|(_, url)| url)
        })
    };
    let wide = ["TitledHeroArt", "BrandedKeyArt", "SuperHeroArt", "Screenshot"];
    let hero_url = best(&wide, 960).map(|url| url.to_string());
    let cover_url = best(&wide, 300).map(|mut url| {
        url.query_pairs_mut().extend_pairs([("w", "480"), ("h", "270"), ("q", "85")]);
        url.to_string()
    });
    Ok(cover_url.map(|cover| ArtworkOverride { cover_url: Some(cover), hero_url, ..ArtworkOverride::default() }))
}

async fn fortnite_artwork(client: &Client) -> Result<Option<ArtworkOverride>, String> {
    let response: Value = client.get("https://store-content.ak.epicgames.com/api/en-US/content/products/fortnite")
        .send().await.and_then(reqwest::Response::error_for_status)
        .map_err(|error| error.to_string())?.json().await.map_err(|error| error.to_string())?;
    let page = response["pages"].as_array().and_then(|pages| {
        pages.iter().find(|page| page["type"].as_str() == Some("productHome"))
    });
    let hero = page.and_then(|page| page.pointer("/data/hero/backgroundImageUrl"));
    Ok(cdn_image(hero, "unrealengine.com").map(|url| {
        let mut cover = url.clone();
        cover.query_pairs_mut().extend_pairs([("resize", "1"), ("w", "480"), ("h", "270"), ("quality", "medium")]);
        ArtworkOverride {
            cover_url: Some(cover.to_string()),
            hero_url: Some(url.to_string()),
            ..ArtworkOverride::default()
        }
    }))
}

pub async fn resolve_game_artwork(title: &str, platform: &str, external_id: Option<&str>) -> Result<Option<ArtworkOverride>, String> {
    let client = build_client()?;
    let normalized = normalized_title(title);
    if platform == "epic" && (external_id == Some("Fortnite") || normalized == "fortnite") {
        return fortnite_artwork(&client).await;
    }
    if let Some(id) = match normalized.as_str() {
        "minecraftlauncher" => Some("9PGW18NPBZV5"),
        "roblox" | "robloxwindows" => Some("9PMF91N3LZ3M"),
        _ => None,
    } {
        return microsoft_artwork(&client, id).await;
    }
    let id = if platform == "steam" { external_id.and_then(|id| id.parse().ok()) } else { None };
    match id {
        Some(id) => steam_artwork(&client, id).await,
        None => match find_steam_id(&client, title).await? {
            Some(id) => steam_artwork(&client, id).await,
            None => Ok(None),
        },
    }
}
