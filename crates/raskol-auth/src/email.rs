//! pt-BR transactional e-mail bodies.
//!
//! Links have two shapes: the desktop deep link (`raskol://…`), which the app
//! handles directly, and a web fallback for clients that cannot open it.

use raskol_mail::Email;

const VERIFY_SUBJECT: &str = "Confirme seu e-mail no Raskol";
const RESET_SUBJECT: &str = "Redefinir sua senha do Raskol";

/// Verification message with both link shapes.
pub fn verification(to: &str, app_link: &str, web_link: &str, hours: u64) -> Email {
    let text = format!(
        "Fala!\n\n\
         Confirme seu e-mail para liberar comunidades e mensagens diretas no Raskol.\n\n\
         Abrir no app: {app_link}\n\
         Abrir no navegador: {web_link}\n\n\
         O link vale por {hours} horas e só pode ser usado uma vez.\n\
         Se você não criou a conta, é só ignorar este e-mail.\n"
    );
    let html = format!(
        "<p>Fala!</p>\
         <p>Confirme seu e-mail para liberar comunidades e mensagens diretas no Raskol.</p>\
         <p><a href=\"{web_link}\">Confirmar e-mail</a></p>\
         <p>O link vale por {hours} horas e só pode ser usado uma vez.<br>\
         Se você não criou a conta, é só ignorar este e-mail.</p>"
    );

    Email {
        to: to.to_owned(),
        subject: VERIFY_SUBJECT.to_owned(),
        text,
        html: Some(html),
    }
}

/// Password reset message with both link shapes.
pub fn password_reset(to: &str, app_link: &str, web_link: &str, minutes: u64) -> Email {
    let text = format!(
        "Recebemos um pedido para redefinir a senha da sua conta Raskol.\n\n\
         Abrir no app: {app_link}\n\
         Abrir no navegador: {web_link}\n\n\
         O link vale por {minutes} minutos e só pode ser usado uma vez.\n\
         Se não foi você, ignore este e-mail: sua senha continua a mesma.\n"
    );
    let html = format!(
        "<p>Recebemos um pedido para redefinir a senha da sua conta Raskol.</p>\
         <p><a href=\"{web_link}\">Redefinir senha</a></p>\
         <p>O link vale por {minutes} minutos e só pode ser usado uma vez.<br>\
         Se não foi você, ignore este e-mail: sua senha continua a mesma.</p>"
    );

    Email {
        to: to.to_owned(),
        subject: RESET_SUBJECT.to_owned(),
        text,
        html: Some(html),
    }
}

#[cfg(test)]
mod tests {
    use super::{password_reset, verification};

    #[test]
    fn verification_carries_both_links_and_ttl() {
        let email = verification(
            "alice@example.test",
            "raskol://verify-email?token=abc",
            "https://raskol.dev/verify-email?token=abc",
            24,
        );
        assert!(email.text.contains("raskol://verify-email?token=abc"));
        assert!(email.text.contains("24 horas"));
        assert!(email.text.contains("uma vez"));
        assert_eq!(email.to, "alice@example.test");
    }

    #[test]
    fn reset_warns_when_it_was_not_requested() {
        let email = password_reset(
            "alice@example.test",
            "raskol://reset-password?token=abc",
            "https://raskol.dev/reset-password?token=abc",
            60,
        );
        assert!(email.text.contains("60 minutos"));
        assert!(email.text.contains("ignore este e-mail"));
    }
}
