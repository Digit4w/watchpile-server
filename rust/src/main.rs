use anyhow::Result;
use watchpile_server::{Server, config::Config};

#[tokio::main]
async fn main() -> Result<()> {
    // Antes de subir: um sinal que chegasse entre as duas coisas mataria o
    // processo sem fechar o banco.
    let stop = stop_signal()?;
    let server = Server::start(Config::from_env()?).await?;
    stop.await;
    server.close()?;
    // Sem isto o runtime esperaria uma tarefa que bloqueia terminar.
    std::process::exit(0);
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
