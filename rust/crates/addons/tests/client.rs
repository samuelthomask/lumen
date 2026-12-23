use std::time::Duration;

use lumen_addons::{AddonUrl, Client, Error, Source};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Malý místní server: na každou cestu vrátí, co určí `reply`; `None` neodpoví vůbec.
async fn serve(reply: fn(&str) -> Option<(u16, &'static str)>) -> AddonUrl {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut buffer = [0; 4096];
                let size = socket.read(&mut buffer).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..size]).into_owned();
                let path = request.split(' ').nth(1).unwrap_or_default();
                match reply(path) {
                    Some((status, body)) => {
                        let head = format!(
                            "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = socket.write_all((head + body).as_bytes()).await;
                    }
                    None => tokio::time::sleep(Duration::from_secs(30)).await,
                }
            });
        }
    });
    AddonUrl::parse(&format!("http://127.0.0.1:{port}/tajny-klic/manifest.json")).unwrap()
}

#[tokio::test]
async fn one_bad_item_does_not_drop_the_rest() {
    let addon = serve(|path| {
        assert_eq!(path, "/tajny-klic/stream/movie/tt1.json");
        Some((200, r#"{"streams":[{"name":"4K","url":"https://x/a.mkv"},5,{"name":{"a":1},"url":"https://x/b.mkv"}]}"#))
    })
    .await;
    let streams = Client::default()
        .streams(&addon, "movie", "tt1")
        .await
        .unwrap();
    assert_eq!(streams.len(), 2);
    assert_eq!(
        streams[0].source(),
        Source::Direct {
            url: "https://x/a.mkv".into(),
            headers: vec![]
        }
    );
}

#[tokio::test]
async fn errors_never_contain_the_url() {
    let broken = serve(|path| {
        Some(if path.contains("manifest") {
            (500, "")
        } else {
            (200, "<html>")
        })
    })
    .await;
    let client = Client::new(Duration::from_millis(300));
    assert_eq!(
        client.manifest(&broken).await.unwrap_err(),
        Error::Status(500)
    );
    assert_eq!(
        client.streams(&broken, "movie", "tt1").await.unwrap_err(),
        Error::Invalid
    );
    let silent = serve(|_| None).await;
    assert_eq!(client.manifest(&silent).await.unwrap_err(), Error::Timeout);
    let nobody = AddonUrl::parse("http://127.0.0.1:1/tajny-klic").unwrap();
    // Windows odmítne spojení až asi po dvou sekundách, proto běžný limit.
    let error = Client::default().manifest(&nobody).await.unwrap_err();
    assert_eq!(error, Error::Offline);
    assert!(!format!("{error} {error:?}").contains("tajny"));
}

#[tokio::test]
async fn empty_answers_are_fine() {
    let addon = serve(|path| {
        Some((
            200,
            if path.contains("subtitles") {
                r#"{"subtitles":null}"#
            } else {
                "{}"
            },
        ))
    })
    .await;
    let client = Client::default();
    assert!(
        client
            .streams(&addon, "movie", "tt1")
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        client
            .subtitles(&addon, "movie", "tt1")
            .await
            .unwrap()
            .is_empty()
    );
}
