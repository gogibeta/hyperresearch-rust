use anyhow::Result;
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Serialize)]
pub struct OaResolution {
    pub oa_url: String,
    pub oa_source: String,
    pub oa_version: Option<String>,
    pub oa_license: Option<String>,
}

pub async fn resolve_open_access(doi: &str, contact_email: &str) -> Result<Option<OaResolution>> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .user_agent("hyperresearch-rust/0.13.3")
        .build()?;

    let clean_doi = doi.trim().trim_start_matches("https://doi.org/").trim_start_matches("doi:");
    let email = if contact_email.is_empty() {
        "research@hyperresearch.local"
    } else {
        contact_email
    };

    // 1. Unpaywall
    let up_url = format!(
        "https://api.unpaywall.org/v2/{}?email={}",
        clean_doi, email
    );
    if let Ok(resp) = client.get(&up_url).send().await {
        if resp.status().is_success() {
            if let Ok(v) = resp.json::<Value>().await {
                if let Some(loc) = v.get("best_oa_location").and_then(|x| x.as_object()) {
                    let url_opt = loc
                        .get("url_for_pdf")
                        .and_then(|x| x.as_str())
                        .or_else(|| loc.get("url").and_then(|x| x.as_str()));
                    if let Some(u) = url_opt {
                        return Ok(Some(OaResolution {
                            oa_url: u.to_string(),
                            oa_source: "unpaywall".into(),
                            oa_version: loc.get("version").and_then(|x| x.as_str()).map(|s| s.into()),
                            oa_license: loc.get("license").and_then(|x| x.as_str()).map(|s| s.into()),
                        }));
                    }
                }
            }
        }
    }

    // 2. Europe PMC
    let epmc_url = format!(
        "https://www.ebi.ac.uk/europepmc/webservices/rest/search?query=DOI:\"{}\"&format=json&resultType=core",
        clean_doi
    );
    if let Ok(resp) = client.get(&epmc_url).send().await {
        if resp.status().is_success() {
            if let Ok(v) = resp.json::<Value>().await {
                if let Some(arr) = v["resultList"]["result"].as_array() {
                    if let Some(first) = arr.first() {
                        if let Some(urls) = first["fullTextUrlList"]["fullTextUrl"].as_array() {
                            for u in urls {
                                if u["availabilityCode"].as_str() == Some("OA") {
                                    if let Some(href) = u["url"].as_str() {
                                        return Ok(Some(OaResolution {
                                            oa_url: href.to_string(),
                                            oa_source: "europepmc".into(),
                                            oa_version: Some("publishedVersion".into()),
                                            oa_license: None,
                                        }));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(None)
}
