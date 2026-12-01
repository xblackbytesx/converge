//! Demo data for looking at the website (screenshots, design work): three
//! people, two connections with models, personas, keys and a week of usage
//! made through the real `/v1` path against the stand-in upstream. Never
//! part of `make test`: run on purpose; the database is dropped, created
//! anew and kept,
//!
//!   CONVERGE_DEMO_DATABASE_URL=postgres://.../converge_demo \
//!     cargo test -p converge-server --test demo_seed -- --ignored
//!
//! then serve that database with `CONVERGE_SECRET_KEY` set to 32 bytes of
//! 0x09 (`CQkJ...`, printed at the end) and log in as `alex@example.com` /
//! `correct horse battery`.

mod common;

use common::upstream::{UPSTREAM_KEY, Upstream};
use common::{PASSWORD, SECRET, api};
use converge_core::persona::{Params, PromptMode};
use converge_server::auth::Role;
use converge_server::connections::{ConnInput, Kind, Responses};
use converge_server::personas::{By, PersonaInput};
use converge_server::{AppState, MIGRATOR, connections, keys, personas, router, users};
use serde_json::json;
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPoolOptions;

#[tokio::test]
#[ignore]
async fn seed_demo() {
    let Ok(url) = std::env::var("CONVERGE_DEMO_DATABASE_URL") else {
        eprintln!("SKIP: CONVERGE_DEMO_DATABASE_URL unset");
        return;
    };
    let (base, name) = url.rsplit_once('/').unwrap();
    let admin = PgPoolOptions::new().max_connections(1).connect(&format!("{base}/postgres")).await.unwrap();
    sqlx::query(AssertSqlSafe(format!("DROP DATABASE IF EXISTS {name} WITH (FORCE)"))).execute(&admin).await.unwrap();
    sqlx::query(AssertSqlSafe(format!("CREATE DATABASE {name}"))).execute(&admin).await.unwrap();
    let pool = PgPoolOptions::new().max_connections(4).connect(&url).await.unwrap();
    MIGRATOR.run(&pool).await.unwrap();
    let st = AppState { cookie_secure: false, ..AppState::new(pool.clone(), &SECRET) };
    let up = Upstream::start().await;

    let mut people = Vec::new();
    for (email, display, role) in [
        ("alex@example.com", "Alex", Role::Admin),
        ("sam@example.com", "Sam", Role::User),
        ("robin@example.com", "Robin", Role::User),
    ] {
        let id = users::create(&pool, email, role).await.unwrap();
        users::set_password(&pool, email, PASSWORD).await.unwrap();
        sqlx::query("UPDATE users SET display_name = $2, tz = 'Europe/Amsterdam' WHERE id = $1")
            .bind(id)
            .bind(display)
            .execute(&pool)
            .await
            .unwrap();
        people.push(id);
    }
    let [alex, sam, robin] = [people[0], people[1], people[2]];
    users::create_invite(&pool, alex, Role::User, "Jordan's laptop").await.unwrap();

    let conn = |name: &str, slug: &str, credential: Option<&str>| ConnInput {
        kind: Kind::OpenAi,
        name: name.into(),
        slug: slug.into(),
        base_url: up.base.clone(),
        credential: credential.map(str::to_string),
        headers: Some(vec![]),
        responses: Responses::Translate,
        token_field: "max_tokens".into(),
        first_byte_secs: 600,
        chunk_secs: 120,
        enabled: true,
    };
    let local = connections::create(&pool, &st.secrets, &conn("llama-swap", "local", None)).await.unwrap();
    let cloud = connections::create(&pool, &st.secrets, &conn("OpenRouter", "or", Some(UPSTREAM_KEY))).await.unwrap();
    let qwen = connections::add_model(&pool, local, "local/qwen3-30b-a3b", "stream").await.unwrap();
    let gemma = connections::add_model(&pool, local, "local/gemma-4-12b", "json").await.unwrap();
    connections::add_model(&pool, local, "local/embed-small", "embed").await.unwrap();
    let sonnet = connections::add_model(&pool, cloud, "or/claude-sonnet-5.5", "stream").await.unwrap();
    connections::add_model(&pool, cloud, "or/broken-preview", "error").await.unwrap();

    let persona = |id: &str, title: &str, description: &str, model, prompt: &str| PersonaInput {
        public_id: id.into(),
        title: title.into(),
        description: description.into(),
        model_id: model,
        system_prompt: prompt.into(),
        prompt_mode: PromptMode::Prepend,
        prompt_visible: true,
        params: Params::from_json(&json!({"temperature": {"mode": "default", "value": 0.7}})),
        enabled: true,
    };
    let by = By { id: alex, name: "Alex" };
    let helper = personas::create(
        &pool,
        by,
        &persona(
            "image-prompt-helper",
            "AI image prompt helper",
            "Turns a rough idea into a detailed prompt for FLUX and friends.",
            gemma,
            "You write prompts for image models. Ask for the subject, the mood and the style, then answer with one paragraph.",
        ),
    )
    .await
    .unwrap();
    let reviewer = personas::create(
        &pool,
        By { id: alex, name: "Alex" },
        &persona(
            "code-reviewer",
            "Code reviewer",
            "Reads a diff and points at bugs first, style last.",
            qwen,
            "You review code. List correctness problems first, with the line, then anything else in one short list.",
        ),
    )
    .await
    .unwrap();
    personas::create(
        &pool,
        By { id: alex, name: "Alex" },
        &persona("translator-nl", "Dutch translator", "English in, natural Dutch out.", sonnet, "Translate to Dutch."),
    )
    .await
    .unwrap();
    keys::set_grants(&pool, sam, false, &[qwen, gemma], &[helper, reviewer]).await.unwrap();
    keys::set_grants(&pool, robin, true, &[], &[]).await.unwrap();
    st.reload().await.unwrap();

    let (_, alex_key) = keys::create(&pool, alex, "Open WebUI", 0, None).await.unwrap();
    keys::create(&pool, alex, "Laptop (Codex)", 90, None).await.unwrap();
    let (_, sam_key) = keys::create(&pool, sam, "Krita plugin", 365, None).await.unwrap();
    let (_, robin_key) = keys::create(&pool, robin, "Home Assistant", 0, None).await.unwrap();
    st.reload().await.unwrap();

    let app = router(st.clone());
    let calls = [
        (&alex_key, "local/qwen3-30b-a3b", true),
        (&alex_key, "code-reviewer", true),
        (&alex_key, "or/claude-sonnet-5.5", true),
        (&alex_key, "or/broken-preview", false),
        (&sam_key, "image-prompt-helper", false),
        (&sam_key, "local/gemma-4-12b", false),
        (&robin_key, "translator-nl", true),
        (&robin_key, "local/qwen3-30b-a3b", true),
    ];
    for round in 0..9 {
        for (key, model, stream) in &calls {
            if round % 3 == 2 && model.starts_with("or/") {
                continue;
            }
            let body = json!({"model": model, "stream": stream, "messages": [{"role": "user", "content": "Hi"}]});
            api(&app, "POST", "/v1/chat/completions", Some(key), Some(body)).await;
        }
    }
    st.usage.flush().await;
    // The stand-in answers instantly with tiny counts: spread the rows over a
    // week and give them the figures of real use.
    sqlx::query(
        "UPDATE usage SET at = now() - (id % 7) * interval '1 day' - random() * interval '10 hours',
                prompt_tokens = CASE WHEN status < 400 THEN 200 + (random() * 6000)::bigint ELSE 0 END,
                cached_tokens = CASE WHEN status < 400 AND id % 3 = 0 THEN (random() * 1500)::bigint ELSE 0 END,
                completion_tokens = CASE WHEN status < 400 THEN 40 + (random() * 1400)::bigint ELSE 0 END,
                ttfb_ms = 90 + (random() * 900)::int,
                total_ms = 600 + (random() * 9000)::int",
    )
    .execute(&pool)
    .await
    .unwrap();
    eprintln!(
        "seeded: CONVERGE_SECRET_KEY=CQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQk= ; log in as alex@example.com / {PASSWORD}"
    );
}
