//! Локаль дочерней оболочки при запуске без окружения терминала.
use objc2_foundation::NSLocale;
use std::ffi::CString;

const FALLBACK: &str = "en_US.UTF-8";

pub(super) fn system_lang() -> String {
    let locale = NSLocale::currentLocale();
    let region = if objc2::available!(macos = 14.0) {
        locale.regionCode()
    } else {
        // До macOS 14 у NSLocale нет regionCode.
        #[allow(deprecated)]
        locale.countryCode()
    };
    utf8_locale(
        &locale.languageCode().to_string(),
        region.map(|s| s.to_string()).as_deref(),
    )
}

fn utf8_locale(language: &str, region: Option<&str>) -> String {
    let Some(region) = region else {
        return FALLBACK.into();
    };
    let name = format!("{language}_{region}.UTF-8");
    let Ok(c_name) = CString::new(name.as_str()) else {
        return FALLBACK.into();
    };
    // NSLocale допускает сочетания языка и региона, которых нет в libc.
    // SAFETY: строка живёт до конца вызова. Объект локали создаётся отдельно
    // от глобального окружения и освобождается один раз при успешном создании.
    unsafe {
        let locale = libc::newlocale(libc::LC_ALL_MASK, c_name.as_ptr(), std::ptr::null_mut());
        if locale.is_null() {
            return FALLBACK.into();
        }
        libc::freelocale(locale);
    }
    name
}

#[cfg(test)]
#[path = "locale_tests.rs"]
mod tests;
