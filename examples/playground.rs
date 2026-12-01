//! Read-only smoke test against the real API. Requires a key with `READ_ACCOUNTS`.
//!
//! ```bash
//! cp .env.example .env  # then add SEQUENCE_API_KEY
//! cargo run --example playground --features env-file
//! ```

use sequence_rs::prelude::*;
use tracing::info;

#[tokio::main]
async fn main() -> eyre::Result<()> {
    tracing_subscriber::fmt::init();

    let client = Sequence::with_config(
        Credentials::from_env()?,
        Config {
            called_reason: Some("playground/smoke-test".to_owned()),
            ..Default::default()
        },
    )?;

    info!("listing accounts (one page)");
    let page = client.accounts(&ListAccountsParams::default()).await?;
    for a in &page.items {
        println!("{}  {}  ({:?})", a.id, a.name, a.account_type);
    }

    info!("streaming every account");
    let all: Vec<_> = client
        .accounts_stream(&ListAccountsParams::default())
        .try_collect()
        .await?;
    println!("{} accounts total", all.len());

    if let Some(first) = all.first() {
        let full = client.account(&first.id).await?;
        if let Some(balance) = full.balance {
            println!(
                "balance: {:?} cents (as of {:?})",
                balance.balance_in_cents, balance.balance_last_updated_at
            );
        }
    }

    // A dry-run transfer moves no money but needs `MANUAL_TRANSFER`:
    //
    // use sequence_rs::model::transfer::CreateTransferRequest;
    // let mut req = CreateTransferRequest::new(source_id, destination_id, 100);
    // req.simulation = Some(true);
    // let t = client.create_transfer(&req, None).await?;
    // println!("simulated transfer {} -> {:?}", t.id, t.status);

    Ok(())
}
