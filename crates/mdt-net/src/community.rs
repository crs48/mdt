//! Pull only. Never announce a local graph to an unsolicited peer or leak
//! pending invitations. As with posts, the peer must pull to see new receipts.
use super::Request;
use anyhow::Result;
use mdt_core::{
    Store,
    community::{MAX_GRAPH, Reason},
};
use std::sync::Arc;
use tokio::task::spawn_blocking;

pub(super) fn reply(store: &Store, root: &str, digest: &str) -> Result<Vec<u8>> {
    if let Some(graph) = store.community_graph()?
        && graph.root() == root
        && graph.digest()? != digest
    {
        return Ok(serde_json::to_vec(&graph)?);
    }
    Ok(vec![])
}

pub(super) async fn pull(
    store: Arc<Store>,
    connection: &iroh::endpoint::Connection,
    peer: &str,
    delivered: bool,
) -> Result<()> {
    let local = store.clone();
    let author = peer.to_owned();
    let request = spawn_blocking(move || -> Result<_> {
        if local.is_blocked(&author)? {
            return Ok(None);
        }
        if delivered {
            local.thank_post_author(&author, Reason::Seeding)?;
        }
        let Some(graph) = local.community_graph()? else {
            return Ok(None);
        };
        Ok(Some(Request::Community {
            root: graph.root().into(),
            digest: graph.digest()?,
        }))
    })
    .await??;
    let Some(request) = request else {
        return Ok(());
    };
    let (mut send, mut recv) = connection.open_bi().await?;
    send.write_all(&serde_json::to_vec(&request)?).await?;
    send.finish()?;
    let bytes = recv.read_to_end(MAX_GRAPH).await?;
    if !bytes.is_empty() {
        let author = peer.to_owned();
        spawn_blocking(move || -> Result<()> {
            store.community_merge(serde_json::from_slice(&bytes)?)?;
            if delivered {
                store.thank_post_author(&author, Reason::Seeding)?;
            }
            Ok(())
        })
        .await??;
    }
    Ok(())
}
