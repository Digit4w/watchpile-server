//! `salt:hash` em hexadecimal, com o scrypt e os parâmetros padrão do Node: a
//! senha criada num servidor entra no outro.

use anyhow::Result;
use scrypt::Params;
use subtle::ConstantTimeEq;

use crate::session::random_hex;

const KEY_LENGTH: usize = 64;

/// Leva dezenas de milissegundos. Chamar de uma thread que pode bloquear.
pub fn hash(password: &str) -> Result<String> {
    let salt = random_hex::<16>()?;
    let key = derive(password, &salt)?;
    Ok(format!("{salt}:{}", hex::encode(key)))
}

pub fn verify(password: &str, stored: &str) -> bool {
    let Some((salt, hash)) = stored.split_once(':') else {
        return false;
    };
    let (Ok(stored), Ok(candidate)) = (hex::decode(hash), derive(password, salt)) else {
        return false;
    };
    candidate.ct_eq(&stored).into()
}

/// O sal entra como TEXTO, e não como os bytes que ele representa. É como o
/// servidor Node o passa.
fn derive(password: &str, salt: &str) -> Result<[u8; KEY_LENGTH]> {
    let mut key = [0; KEY_LENGTH];
    let params = Params::new(14, 8, 1)?;
    scrypt::scrypt(password.as_bytes(), salt.as_bytes(), &params, &mut key)?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_the_right_password() {
        let stored = hash("senha-inventada").unwrap();
        assert!(verify("senha-inventada", &stored));
        assert!(!verify("senha-errada", &stored));
    }

    #[test]
    fn refuses_a_stored_value_it_cannot_read() {
        for stored in ["", "x", "salt:", "salt:zz"] {
            assert!(!verify("senha-inventada", stored));
        }
    }
}
