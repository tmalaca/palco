//! What a download does when the site fails. The site is a small one on this computer.

/// A site that answers these, one for each request, and how many were asked.
fn site(answers: &'static [&'static str]) -> (String, std::thread::JoinHandle<usize>) {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    l.set_nonblocking(true).unwrap();
    let url = format!("http://{}/", l.local_addr().unwrap());
    let served = std::thread::spawn(move || {
        let (mut n, end) = (0, std::time::Instant::now() + std::time::Duration::from_secs(2));
        while std::time::Instant::now() < end {
            let Ok((mut c, _)) = l.accept() else {
                std::thread::sleep(std::time::Duration::from_millis(10));
                continue;
            };
            c.set_nonblocking(false).unwrap();
            let _ = c.read(&mut [0; 4096]);
            let a = answers[n.min(answers.len() - 1)];
            write!(c, "HTTP/1.1 {a}\r\nContent-Length: 2\r\nConnection: close\r\n\r\nla").unwrap();
            n += 1;
        }
        n
    });
    (url, served)
}

#[test]
fn a_hiccup_of_the_site_is_asked_once_more() {
    let (passing, asked) = site(&["503 Busy", "200 OK"]);
    let (broken, asked_broken) = site(&["500 Broken"]);
    let (missing, asked_missing) = site(&["404 Not Found"]);
    assert_eq!(super::fetch(&passing).unwrap(), "la");
    assert!(super::fetch(&broken).unwrap_err().contains("500"));
    assert!(super::fetch(&missing).is_err());
    assert_eq!((asked.join().unwrap(), asked_broken.join().unwrap(), asked_missing.join().unwrap()), (2, 2, 1));
}
