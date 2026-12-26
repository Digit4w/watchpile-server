use std::{
    io::{Read, Write},
    net::{Ipv4Addr, TcpStream},
    time::Duration,
};

use anyhow::{Result, ensure};
use watchpile_server::{Server, config::Config};

#[tokio::main]
async fn main() -> Result<()> {
    let config = Config::from_env()?;
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        return healthcheck(&config);
    }
    // Antes de subir: um sinal que chegasse entre as duas coisas mataria o
    // processo sem fechar o banco.
    let stop = stop_signal()?;
    let server = Server::start(config).await?;
    stop.await;
    server.close()?;
    // Sem isto o runtime esperaria uma tarefa que bloqueia terminar.
    std::process::exit(0);
}

/// O `HEALTHCHECK` do container, que não tem outro programa para fazer o pedido.
fn healthcheck(config: &Config) -> Result<()> {
    let limit = Some(Duration::from_secs(4));
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, config.port))?;
    stream.set_read_timeout(limit)?;
    stream.set_write_timeout(limit)?;
    stream.write_all(b"GET /health HTTP/1.0\r\n\r\n")?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer)?;
    let status = answer.lines().next().unwrap_or_default();
    ensure!(status.contains(" 200 "), "unhealthy: {status}");
    Ok(())
}

/// `SIGTERM` é o do `docker stop`. Como PID 1 do container o processo só recebe
/// sinal que ele mesmo trata.
#[cfg(unix)]
fn stop_signal() -> std::io::Result<impl Future<Output = ()>> {
    use tokio::signal::unix::{SignalKind, signal};

    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    Ok(async move {
        tokio::select! {
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
        }
    })
}

#[cfg(windows)]
fn stop_signal() -> std::io::Result<impl Future<Output = ()>> {
    let mut interrupt = tokio::signal::windows::ctrl_c()?;
    Ok(async move {
        interrupt.recv().await;
    })
}
