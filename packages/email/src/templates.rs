use chrono::Datelike;

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn otp(otp: &str) -> String {
    let otp = escape(otp);
    let year = chrono::Utc::now().year();
    format!(
        r#"<!DOCTYPE html>
<html lang="en" dir="ltr">
  <head>
    <meta content="text/html; charset=UTF-8" http-equiv="Content-Type" />
    <meta name="x-apple-disable-message-reformatting" />
  </head>
  <body style="background-color:#f6f9fc;font-family:ui-sans-serif,system-ui,-apple-system,'Segoe UI',Roboto,'Helvetica Neue',Arial,sans-serif;margin:0;padding:0">
    <div style="display:none;overflow:hidden;line-height:1px;opacity:0;max-height:0;max-width:0">Your OTP Code for Codeforces</div>
    <table align="center" width="100%" role="presentation" cellspacing="0" cellpadding="0" border="0"
      style="max-width:600px;background-color:#ffffff;margin:40px auto 64px auto;padding:20px 20px 48px 20px;border-radius:8px;box-shadow:0 1px 2px 0 rgba(0,0,0,0.05)">
      <tbody><tr><td>
        <h1 style="color:#ffffff;font-size:24px;font-weight:600;line-height:40px;margin:0;background-color:#000000;padding:24px;text-align:center;border-top-left-radius:8px;border-top-right-radius:8px">Codeforces</h1>
        <table width="100%" role="presentation" cellspacing="0" cellpadding="0" border="0" style="padding:40px 32px;text-align:center">
          <tbody><tr><td>
            <p style="color:#333333;font-size:16px;line-height:24px;margin:0 0 24px 0;text-align:left">Hello,</p>
            <p style="color:#333333;font-size:16px;line-height:24px;margin:0 0 24px 0;text-align:left">You requested a one-time password (OTP) for your Codeforces account. Please use the following code to complete your verification:</p>
            <table role="presentation" cellspacing="0" cellpadding="0" border="0" style="background-color:#f0f4f8;border-radius:8px;padding:8px;display:inline-block;margin-bottom:24px;min-width:200px">
              <tbody><tr><td>
                <p style="font-family:ui-monospace,SFMono-Regular,Menlo,Monaco,Consolas,monospace;font-size:30px;font-weight:700;color:#2d3748;letter-spacing:6px;margin:0;text-align:center">{otp}</p>
              </td></tr></tbody>
            </table>
            <p style="color:#333333;font-size:16px;line-height:24px;margin:0 0 24px 0;text-align:left">This code will expire in 10 minutes. If you did not request this code, please ignore this email.</p>
          </td></tr></tbody>
        </table>
        <table width="100%" role="presentation" cellspacing="0" cellpadding="0" border="0" style="color:#718096;font-size:12px;text-align:center;margin-top:24px;border-top:1px solid #edf2f7;padding-top:24px">
          <tbody><tr><td>
            <p style="margin:8px 0">&copy; {year} Codeforces. All rights reserved.</p>
            <p style="margin:8px 0">This is an automated message, please do not reply.</p>
          </td></tr></tbody>
        </table>
      </td></tr></tbody>
    </table>
  </body>
</html>"#
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn otp_is_embedded_and_escaped() {
        let html = super::otp("12<34");
        assert!(html.contains("12&lt;34"));
    }
}
