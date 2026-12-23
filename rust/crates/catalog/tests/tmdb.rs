use lumen_catalog::{Error, Kind, List, Tmdb};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn serve(reply: fn(&str) -> (u16, &'static str)) -> Tmdb {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut buffer = [0; 4096];
            let size = socket.read(&mut buffer).await.unwrap_or(0);
            let request = String::from_utf8_lossy(&buffer[..size]).into_owned();
            let (status, body) = reply(request.split(' ').nth(1).unwrap_or_default());
            let head = format!(
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = socket.write_all((head + body).as_bytes()).await;
        }
    });
    Tmdb::with_base(&base, "klic", true)
}

#[tokio::test]
async fn details_prefer_czech_and_fall_back_to_english() {
    let tmdb = serve(|path| {
        assert!(path.starts_with("/movie/7?language=cs-CZ&") && path.ends_with("&api_key=klic"), "{path}");
        (200, r#"{"id":7,"title":"Noc","overview":"","release_date":"1968-10-04","vote_average":7.64,"runtime":96,
            "backdrop_path":"/b.jpg","poster_path":null,"genres":[{"name":"Horor"}],
            "external_ids":{"imdb_id":"tt0063350"},
            "credits":{"cast":[{"name":"Duane Jones"}],"crew":[{"job":"Writer","name":"X"},{"job":"Director","name":"George A. Romero"}]},
            "images":{"logos":[{"iso_639_1":"en","file_path":"/en.png"},{"iso_639_1":"cs","file_path":"/cs.svg"},{"iso_639_1":"cs","file_path":"/cs.png"}]},
            "translations":{"translations":[{"iso_639_1":"en","data":{"overview":"English text"}}]}}"#)
    })
    .await;
    let details = tmdb.details(Kind::Movie, 7).await.unwrap();
    assert_eq!(details.imdb.as_deref(), Some("tt0063350"));
    assert_eq!(details.item.overview, "English text");
    assert_eq!(
        (
            details.item.year.as_str(),
            details.item.rating.as_str(),
            details.runtime
        ),
        ("1968", "7.6", 96)
    );
    assert_eq!(details.logo, "https://image.tmdb.org/t/p/w500/cs.png");
    assert_eq!(details.directors, ["George A. Romero"]);
    assert_eq!(details.item.poster, "");
}

#[tokio::test]
async fn search_skips_people() {
    let tmdb = serve(|_| (200, r#"{"results":[{"id":1,"media_type":"person","name":"A"},{"id":2,"media_type":"tv","name":"B","first_air_date":""}]}"#)).await;
    let found = tmdb.search("Pelíšky & spol").await.unwrap();
    assert_eq!(found.len(), 1);
    assert!(found[0].series && found[0].year.is_empty() && found[0].rating.is_empty());
}

#[tokio::test]
async fn a_bad_key_is_named() {
    let tmdb = serve(|_| (401, "{}")).await;
    assert_eq!(
        tmdb.list(Kind::Movie, List::Popular, 1).await.unwrap_err(),
        Error::Key
    );
}
