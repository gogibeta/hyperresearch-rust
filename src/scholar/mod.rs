use anyhow::Result;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize)]
pub struct ScholarResult {
    pub title: String,
    pub authors: Vec<String>,
    pub year: Option<i64>,
    pub doi: Option<String>,
    pub url: Option<String>,
    pub venue: Option<String>,
    pub citation_count: Option<i64>,
    pub abstract_text: Option<String>,
    pub source: String,
    pub oa_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderInfo {
    pub name: &'static str,
    pub scope: &'static str,
    pub description: &'static str,
    pub requires_key: bool,
}

pub fn list_providers(scope: Option<&str>) -> Vec<ProviderInfo> {
    let all = vec![
        ProviderInfo { name: "openalex", scope: "academic", description: "OpenAlex scholarly graph (250M+ works)", requires_key: false },
        ProviderInfo { name: "crossref", scope: "academic", description: "Crossref DOI metadata and citations", requires_key: false },
        ProviderInfo { name: "core", scope: "academic", description: "CORE open-access full-text aggregator", requires_key: false },
        ProviderInfo { name: "doab", scope: "books", description: "Directory of Open Access Books", requires_key: false },
        ProviderInfo { name: "clinicaltrials", scope: "biomedical", description: "ClinicalTrials.gov registry", requires_key: false },
        ProviderInfo { name: "edgar", scope: "regulatory", description: "SEC EDGAR company filings", requires_key: false },
        ProviderInfo { name: "fred", scope: "economics", description: "Federal Reserve Economic Data", requires_key: true },
        ProviderInfo { name: "repec", scope: "economics", description: "Research Papers in Economics (IDEAS/RePEc)", requires_key: false },
    ];
    match scope {
        Some(sc) if sc != "all" => all.into_iter().filter(|p| p.scope == sc).collect(),
        _ => all,
    }
}

pub fn dedup_results(results: Vec<ScholarResult>) -> Vec<ScholarResult> {
    let mut seen_doi = HashSet::new();
    let mut seen_title = HashSet::new();
    let mut out = Vec::new();
    for r in results {
        if let Some(ref d) = r.doi {
            if !seen_doi.insert(d.to_lowercase()) { continue; }
        }
        let tnorm: String = r.title.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
        if !tnorm.is_empty() && !seen_title.insert(tnorm) { continue; }
        out.push(r);
    }
    out
}

pub async fn search_scholar(
    query: &str,
    sources: Option<&[String]>,
    scope: Option<&str>,
    limit: usize,
    year_from: Option<i64>,
) -> Result<Vec<ScholarResult>> {
    let selected: Vec<String> = match sources {
        Some(s) if !s.is_empty() => s.to_vec(),
        _ => list_providers(scope).into_iter()
            .filter(|p| !p.requires_key || std::env::var("FRED_API_KEY").is_ok())
            .map(|p| p.name.to_string()).collect(),
    };
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent("hyperresearch-rust/0.13.3 (mailto:research@hyperresearch.local)")
        .build()?;

    let mut all = Vec::new();
    for src in selected {
        let mut batch = match src.as_str() {
            "openalex" => search_openalex(&client, query, limit, year_from).await.unwrap_or_default(),
            "crossref" => search_crossref(&client, query, limit, year_from).await.unwrap_or_default(),
            "clinicaltrials" => search_clinicaltrials(&client, query, limit).await.unwrap_or_default(),
            "doab" => search_doab(&client, query, limit).await.unwrap_or_default(),
            "core" => search_core(&client, query, limit).await.unwrap_or_default(),
            "edgar" => search_edgar(&client, query, limit).await.unwrap_or_default(),
            "fred" => search_fred(&client, query, limit).await.unwrap_or_default(),
            _ => Vec::new(),
        };
        all.append(&mut batch);
    }
    let mut deduped = dedup_results(all);
    deduped.sort_by(|a, b| b.citation_count.unwrap_or(0).cmp(&a.citation_count.unwrap_or(0)));
    deduped.truncate(limit);
    Ok(deduped)
}

async fn search_openalex(client: &reqwest::Client, query: &str, limit: usize, year_from: Option<i64>) -> Result<Vec<ScholarResult>> {
    let mut params = vec![("search", query.to_string()), ("per-page", limit.min(50).to_string())];
    if let Some(y) = year_from { params.push(("filter", format!("from_publication_date:{}-01-01", y))); }
    let resp: Value = client.get("https://api.openalex.org/works").query(&params).send().await?.json().await?;
    Ok(resp["results"].as_array().cloned().unwrap_or_default().into_iter().map(|w| {
        let authors = w["authorships"].as_array()
            .map(|a| a.iter().filter_map(|x| x["author"]["display_name"].as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        ScholarResult {
            title: w["display_name"].as_str().unwrap_or("Untitled").into(),
            authors,
            year: w["publication_year"].as_i64(),
            doi: w["doi"].as_str().map(|s| s.trim_start_matches("https://doi.org/").into()),
            url: w["primary_location"]["landing_page_url"].as_str().or_else(|| w["id"].as_str()).map(|s| s.into()),
            venue: w["primary_location"]["source"]["display_name"].as_str().map(|s| s.into()),
            citation_count: w["cited_by_count"].as_i64(),
            abstract_text: None,
            source: "openalex".into(),
            oa_url: w["open_access"]["oa_url"].as_str().map(|s| s.into()),
        }
    }).collect())
}

async fn search_crossref(client: &reqwest::Client, query: &str, limit: usize, year_from: Option<i64>) -> Result<Vec<ScholarResult>> {
    let mut params = vec![("query", query.to_string()), ("rows", limit.min(50).to_string())];
    if let Some(y) = year_from { params.push(("filter", format!("from-pub-date:{}", y))); }
    let resp: Value = client.get("https://api.crossref.org/works").query(&params).send().await?.json().await?;
    Ok(resp["message"]["items"].as_array().cloned().unwrap_or_default().into_iter().map(|w| {
        let title = w["title"].as_array().and_then(|a| a.first()).and_then(|x| x.as_str()).unwrap_or("Untitled").to_string();
        let authors = w["author"].as_array().map(|a| a.iter().map(|x| {
            format!("{} {}", x["given"].as_str().unwrap_or(""), x["family"].as_str().unwrap_or("")).trim().to_string()
        }).filter(|s| !s.is_empty()).collect()).unwrap_or_default();
        ScholarResult {
            title, authors, year: w["published"]["date-parts"][0][0].as_i64(),
            doi: w["DOI"].as_str().map(|s| s.into()),
            url: w["URL"].as_str().map(|s| s.into()),
            venue: w["container-title"][0].as_str().map(|s| s.into()),
            citation_count: w["is-referenced-by-count"].as_i64(),
            abstract_text: w["abstract"].as_str().map(|s| s.into()),
            source: "crossref".into(), oa_url: None,
        }
    }).collect())
}

async fn search_clinicaltrials(client: &reqwest::Client, query: &str, limit: usize) -> Result<Vec<ScholarResult>> {
    let resp: Value = client.get("https://clinicaltrials.gov/api/v2/studies")
        .query(&[("query.term", query), ("pageSize", &limit.min(50).to_string())]).send().await?.json().await?;
    Ok(resp["studies"].as_array().cloned().unwrap_or_default().into_iter().map(|s| {
        let id = s["protocolSection"]["identificationModule"]["nctId"].as_str().unwrap_or("");
        ScholarResult {
            title: s["protocolSection"]["identificationModule"]["briefTitle"].as_str().unwrap_or("Untitled Study").into(),
            authors: Vec::new(), year: None, doi: None,
            url: Some(format!("https://clinicaltrials.gov/study/{}", id)),
            venue: Some("ClinicalTrials.gov".into()), citation_count: None,
            abstract_text: s["protocolSection"]["descriptionModule"]["briefSummary"].as_str().map(|x| x.into()),
            source: "clinicaltrials".into(),
            oa_url: Some(format!("https://clinicaltrials.gov/study/{}", id)),
        }
    }).collect())
}

async fn search_doab(client: &reqwest::Client, query: &str, limit: usize) -> Result<Vec<ScholarResult>> {
    let resp: Value = client.get("https://directory.doabooks.org/rest/search")
        .query(&[("query", query), ("limit", &limit.min(30).to_string())])
        .header("Accept", "application/json").send().await?.json().await?;
    Ok(resp.as_array().cloned().unwrap_or_default().into_iter().map(|b| ScholarResult {
        title: b["name"].as_str().unwrap_or("Untitled Book").into(),
        authors: Vec::new(), year: None, doi: None,
        url: b["handle"].as_str().map(|h| format!("https://directory.doabooks.org/handle/{}", h)),
        venue: Some("DOAB".into()), citation_count: None, abstract_text: None,
        source: "doab".into(), oa_url: None,
    }).collect())
}

async fn search_core(client: &reqwest::Client, query: &str, limit: usize) -> Result<Vec<ScholarResult>> {
    let mut req = client.get("https://api.core.ac.uk/v3/search/works")
        .query(&[("q", query), ("limit", &limit.min(30).to_string())]);
    if let Ok(key) = std::env::var("CORE_API_KEY") { req = req.bearer_auth(key); }
    let resp: Value = req.send().await?.json().await?;
    Ok(resp["results"].as_array().cloned().unwrap_or_default().into_iter().map(|w| ScholarResult {
        title: w["title"].as_str().unwrap_or("Untitled").into(),
        authors: w["authors"].as_array().map(|a| a.iter().filter_map(|x| x["name"].as_str().map(|s| s.into())).collect()).unwrap_or_default(),
        year: w["yearPublished"].as_i64(),
        doi: w["doi"].as_str().map(|s| s.into()),
        url: w["downloadUrl"].as_str().map(|s| s.into()),
        venue: w["publisher"].as_str().map(|s| s.into()),
        citation_count: w["citationCount"].as_i64(),
        abstract_text: w["abstract"].as_str().map(|s| s.into()),
        source: "core".into(),
        oa_url: w["downloadUrl"].as_str().map(|s| s.into()),
    }).collect())
}

async fn search_edgar(client: &reqwest::Client, query: &str, limit: usize) -> Result<Vec<ScholarResult>> {
    let resp: Value = client.get("https://efts.sec.gov/LATEST/search-index").query(&[("q", query)]).send().await?.json().await?;
    Ok(resp["hits"]["hits"].as_array().cloned().unwrap_or_default().into_iter().take(limit).map(|h| {
        let src = &h["_source"];
        ScholarResult {
            title: format!("{} — {}", src["display_names"][0].as_str().unwrap_or("SEC Filing"), src["form"].as_str().unwrap_or("")),
            authors: Vec::new(),
            year: src["file_date"].as_str().and_then(|d| d.get(..4)).and_then(|y| y.parse().ok()),
            doi: None, url: Some("https://www.sec.gov/edgar/search/".into()),
            venue: Some("SEC EDGAR".into()), citation_count: None, abstract_text: None,
            source: "edgar".into(), oa_url: None,
        }
    }).collect())
}

async fn search_fred(client: &reqwest::Client, query: &str, limit: usize) -> Result<Vec<ScholarResult>> {
    let Ok(key) = std::env::var("FRED_API_KEY") else { return Ok(Vec::new()); };
    let resp: Value = client.get("https://api.stlouisfed.org/fred/series/search")
        .query(&[("search_text", query), ("api_key", &key), ("file_type", "json"), ("limit", &limit.min(50).to_string())])
        .send().await?.json().await?;
    Ok(resp["seriess"].as_array().cloned().unwrap_or_default().into_iter().map(|s| {
        let id = s["id"].as_str().unwrap_or("");
        ScholarResult {
            title: s["title"].as_str().unwrap_or(id).into(),
            authors: vec!["Federal Reserve Bank of St. Louis".into()],
            year: None, doi: None,
            url: Some(format!("https://fred.stlouisfed.org/series/{}", id)),
            venue: Some("FRED".into()), citation_count: None,
            abstract_text: s["notes"].as_str().map(|x| x.into()),
            source: "fred".into(),
            oa_url: Some(format!("https://fred.stlouisfed.org/series/{}", id)),
        }
    }).collect())
}

pub fn format_provider_list(scope: Option<&str>) -> Value {
    json!(list_providers(scope))
}
