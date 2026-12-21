//! Payment codes for the restaurant's own bank account, with no payment provider and no fees: the
//! guest scans the code with their banking app, which fills in the account, the amount and a
//! reference; staff confirm the money arrived, as with cash.
//!
//! Each currency has the scheme its banks read: EPC "GiroCode" for SEPA transfers in euros, PayNow
//! (SGQR) in Singapore dollars, UPI in Indian rupees, Pix in Brazilian reais and PromptPay in Thai
//! baht. PayNow, Pix and PromptPay codes follow the EMVCo merchant-presented QR format.

use serde_json::{json, Map, Value};

use crate::error::*;

/// The scheme the banks of a currency read, if TableMan knows one.
pub fn scheme(currency: &str) -> Option<&'static str> {
    match currency {
        "EUR" => Some("epc"),
        "SGD" => Some("paynow"),
        "INR" => Some("upi"),
        "BRL" => Some("pix"),
        "THB" => Some("promptpay"),
        _ => None,
    }
}

/// The checkout method id of a scheme, as in checkout::METHODS.
pub fn method_id(scheme: &str) -> String {
    format!("bank:{scheme}")
}

fn field<'a>(details: &'a Value, name: &str) -> &'a str {
    details[name].as_str().map(str::trim).unwrap_or("")
}

/// Letters, digits and spaces only, as in names on bank transfers.
fn plain(text: &str, max: usize) -> String {
    text.chars().filter(|c| c.is_ascii_alphanumeric() || *c == ' ').take(max).collect::<String>().trim().to_string()
}

/// Checks an IBAN with its check digits (ISO 13616). Returns it without spaces, in capitals.
fn iban(text: &str) -> Option<String> {
    let iban: String = text.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_uppercase();
    if !(15..=34).contains(&iban.len()) || !iban.chars().all(|c| c.is_ascii_alphanumeric()) || !iban[..2].chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let rearranged = format!("{}{}", &iban[4..], &iban[..4]);
    let mut remainder: u32 = 0;
    for c in rearranged.chars() {
        let value = c.to_digit(36)?;
        for digit in value.to_string().chars() {
            remainder = (remainder * 10 + digit.to_digit(10)?) % 97;
        }
    }
    (remainder == 1).then_some(iban)
}

/// Checks the bank details an owner entered for the scheme of their currency, and returns them
/// cleaned, ready to store.
pub fn clean(currency: &str, details: &Value) -> Result<Value, ApiError> {
    let scheme = scheme(currency).ok_or_else(|| bad("TableMan has no bank payment codes for this currency yet."))?;
    let name = field(details, "name");
    let mut out = Map::new();
    out.insert("scheme".into(), json!(scheme));
    match scheme {
        "epc" => {
            if name.is_empty() || name.chars().count() > 70 {
                return Err(bad("Enter the account holder's name, as your bank has it."));
            }
            let iban = iban(field(details, "iban")).ok_or_else(|| bad("This IBAN is not valid. Check it on your bank statement."))?;
            let bic: String = field(details, "bic").chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_uppercase();
            if !bic.is_empty() && (![8, 11].contains(&bic.len()) || !bic.chars().all(|c| c.is_ascii_alphanumeric())) {
                return Err(bad("A BIC has 8 or 11 letters and digits. You can leave it empty."));
            }
            out.insert("name".into(), json!(name));
            out.insert("iban".into(), json!(iban));
            out.insert("bic".into(), json!(bic));
        }
        "paynow" => {
            let id: String = field(details, "id").chars().filter(|c| !c.is_whitespace() && *c != '-').collect::<String>().to_ascii_uppercase();
            let digits = id.trim_start_matches("+65");
            let (proxy, id) = if digits.len() == 8 && digits.chars().all(|c| c.is_ascii_digit()) && ['8', '9'].contains(&digits.chars().next().unwrap_or(' ')) {
                ("mobile", format!("+65{digits}"))
            } else if (9..=10).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric()) {
                ("uen", id)
            } else {
                return Err(bad("Enter the mobile number (such as 9123 4567) or the UEN that PayNow is linked to."));
            };
            out.insert("name".into(), json!(plain(name, 25)));
            out.insert("proxy".into(), json!(proxy));
            out.insert("id".into(), json!(id));
        }
        "upi" => {
            let vpa = field(details, "vpa").to_ascii_lowercase();
            let valid = vpa.split_once('@').is_some_and(|(user, bank)| {
                (2..=256).contains(&user.len())
                    && user.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c))
                    && (2..=64).contains(&bank.len())
                    && bank.chars().all(|c| c.is_ascii_alphanumeric())
            });
            if !valid {
                return Err(bad("Enter your UPI ID, such as gardentable@okhdfcbank."));
            }
            out.insert("name".into(), json!(plain(name, 50)));
            out.insert("vpa".into(), json!(vpa));
        }
        "pix" => {
            let key = field(details, "key");
            if key.is_empty() || key.len() > 77 || !key.is_ascii() {
                return Err(bad("Enter your Pix key: CPF or CNPJ, phone number, email address or random key."));
            }
            let name = plain(name, 25);
            let city = plain(field(details, "city"), 15);
            if name.is_empty() || city.is_empty() {
                return Err(bad("Enter the account holder's name and your city, without accents."));
            }
            out.insert("name".into(), json!(name));
            out.insert("city".into(), json!(city));
            out.insert("key".into(), json!(key));
        }
        "promptpay" => {
            let digits: String = field(details, "id").chars().filter(|c| c.is_ascii_digit()).collect();
            let digits = if digits.len() == 11 && digits.starts_with("66") { format!("0{}", &digits[2..]) } else { digits };
            let valid = (digits.len() == 10 && digits.starts_with('0')) || digits.len() == 13;
            if !valid {
                return Err(bad("Enter the mobile number (such as 081 234 5678) or the 13-digit ID that PromptPay is linked to."));
            }
            out.insert("id".into(), json!(digits));
        }
        _ => unreachable!(),
    }
    Ok(Value::Object(out))
}

/// One EMVCo field: two-digit id, two-digit length, value.
fn tlv(id: &str, value: &str) -> String {
    format!("{id}{:02}{value}", value.len())
}

/// CRC-16/CCITT-FALSE, the check sum at the end of EMVCo codes.
fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for byte in data {
        crc ^= u16::from(*byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

/// Closes an EMVCo code with its check sum.
fn with_crc(mut code: String) -> String {
    code.push_str("6304");
    let crc = crc16(code.as_bytes());
    code.push_str(&format!("{crc:04X}"));
    code
}

fn amount(cents: i64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

/// The content of the code for paying `cents` to the restaurant, with `reference` (letters and
/// digits, such as "TM42") so staff can find the payment in their bank app.
pub fn payload(details: &Value, cents: i64, reference: &str, note: &str) -> Result<String, ApiError> {
    let reference = plain(reference, 25).replace(' ', "");
    let scheme = details["scheme"].as_str().unwrap_or("");
    Ok(match scheme {
        "epc" => {
            // The EPC069-12 format, version 002 (the BIC may be empty), UTF-8.
            let text: String = format!("{reference} {note}").chars().take(140).collect();
            ["BCD", "002", "1", "SCT", field(details, "bic"), field(details, "name"), field(details, "iban"), &format!("EUR{}", amount(cents)), "", "", text.trim()].join("\n")
        }
        "paynow" => {
            let proxy = if details["proxy"] == "uen" { "2" } else { "0" };
            let account = [tlv("00", "SG.PAYNOW"), tlv("01", proxy), tlv("02", field(details, "id")), tlv("03", "0")].concat();
            let name = field(details, "name");
            with_crc(
                [
                    tlv("00", "01"),
                    tlv("01", "12"),
                    tlv("26", &account),
                    tlv("52", "0000"),
                    tlv("53", "702"),
                    tlv("54", &amount(cents)),
                    tlv("58", "SG"),
                    tlv("59", if name.is_empty() { "NA" } else { name }),
                    tlv("60", "Singapore"),
                    tlv("62", &tlv("01", &reference)),
                ]
                .concat(),
            )
        }
        "upi" => {
            // Spaces as %20: some UPI apps show a "+" literally.
            let encode = |text: &str| url::form_urlencoded::byte_serialize(text.as_bytes()).collect::<String>().replace('+', "%20");
            let note: String = format!("{reference} {note}").chars().take(50).collect();
            format!("upi://pay?pa={}&pn={}&am={}&cu=INR&tn={}", encode(field(details, "vpa")), encode(field(details, "name")), amount(cents), encode(note.trim()))
        }
        "pix" => {
            let account = [tlv("00", "br.gov.bcb.pix"), tlv("01", field(details, "key"))].concat();
            with_crc(
                [
                    tlv("00", "01"),
                    tlv("26", &account),
                    tlv("52", "0000"),
                    tlv("53", "986"),
                    tlv("54", &amount(cents)),
                    tlv("58", "BR"),
                    tlv("59", field(details, "name")),
                    tlv("60", field(details, "city")),
                    tlv("62", &tlv("05", if reference.is_empty() { "***" } else { &reference })),
                ]
                .concat(),
            )
        }
        "promptpay" => {
            let id = field(details, "id");
            let target = if id.len() == 10 { tlv("01", &format!("0066{}", &id[1..])) } else { tlv("02", id) };
            let account = [tlv("00", "A000000677010111"), target].concat();
            with_crc([tlv("00", "01"), tlv("01", "12"), tlv("29", &account), tlv("53", "764"), tlv("54", &amount(cents)), tlv("58", "TH")].concat())
        }
        _ => return Err(bad("The bank details are missing. Add them under More → Checkout screen.")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_sum_is_crc_ccitt_false() {
        assert_eq!(crc16(b"123456789"), 0x29B1);
    }

    #[test]
    fn checks_ibans() {
        assert_eq!(iban("DE89 3704 0044 0532 0130 00").as_deref(), Some("DE89370400440532013000"));
        assert_eq!(iban("gb82 west 1234 5698 7654 32").as_deref(), Some("GB82WEST12345698765432"));
        assert!(iban("DE89 3704 0044 0532 0130 01").is_none());
        assert!(iban("12345").is_none());
    }

    #[test]
    fn sepa_codes_carry_account_amount_and_reference() {
        let details = clean("EUR", &json!({"name": "Garden Table", "iban": "DE89 3704 0044 0532 0130 00", "bic": ""})).unwrap();
        let code = payload(&details, 3350, "TM42", "Table 3").unwrap();
        assert_eq!(code, "BCD\n002\n1\nSCT\n\nGarden Table\nDE89370400440532013000\nEUR33.50\n\n\nTM42 Table 3");
    }

    #[test]
    fn emv_codes_end_with_a_valid_check_sum() {
        let cases = [
            ("SGD", json!({"name": "Garden Table", "id": "9123 4567"})),
            ("BRL", json!({"name": "Garden Table", "city": "Sao Paulo", "key": "contato@example.com"})),
            ("THB", json!({"id": "081-234-5678"})),
        ];
        for (currency, details) in cases {
            let details = clean(currency, &details).unwrap();
            let code = payload(&details, 1250, "TM7", "Table 1").unwrap();
            let (body, crc) = code.split_at(code.len() - 4);
            assert!(body.ends_with("6304"), "{code}");
            assert_eq!(crc, format!("{:04X}", crc16(body.as_bytes())), "{code}");
            assert!(code.contains("540512.50"), "{code}");
        }
    }

    #[test]
    fn promptpay_phone_numbers_get_the_country_code() {
        let details = clean("THB", &json!({"id": "0812345678"})).unwrap();
        let code = payload(&details, 100, "", "").unwrap();
        assert!(code.starts_with("00020101021229370016A000000677010111011300668123456785303764"), "{code}");
    }

    #[test]
    fn paynow_takes_mobile_numbers_and_uens() {
        assert_eq!(clean("SGD", &json!({"id": "+65 9123 4567"})).unwrap()["id"], "+6591234567");
        assert_eq!(clean("SGD", &json!({"id": "201912345k"})).unwrap()["proxy"], "uen");
        assert!(clean("SGD", &json!({"id": "123"})).is_err());
    }

    #[test]
    fn upi_links_are_encoded() {
        let details = clean("INR", &json!({"name": "Garden Table", "vpa": "GardenTable@okhdfcbank"})).unwrap();
        let link = payload(&details, 49900, "TM9", "Table 2").unwrap();
        assert_eq!(link, "upi://pay?pa=gardentable%40okhdfcbank&pn=Garden%20Table&am=499.00&cu=INR&tn=TM9%20Table%202");
    }

    #[test]
    fn currencies_without_a_scheme_are_refused() {
        assert!(clean("USD", &json!({})).is_err());
    }
}
