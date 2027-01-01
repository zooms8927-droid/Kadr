use super::*;
#[repr(C, align(4))]
struct Template {
    header: DLGTEMPLATE,
    tail: [u16; 3],
}
struct Prompt {
    owner: HWND,
    message: String,
    ask: bool,
    accept: bool,
    offset: i32,
    max: i32,
    accent: u32,
}
pub unsafe fn prompt(owner: HWND, s: &str, ask: bool, accent: u32) -> bool {
    let mut data = Prompt {
        owner,
        message: s.into(),
        ask,
        accept: !ask,
        offset: 0,
        max: 0,
        accent,
    };
    let template = Template {
        header: DLGTEMPLATE {
            style: WS_POPUP.0 | 0x80,
            cx: 260,
            cy: 140,
            ..Default::default()
        },
        tail: [0; 3],
    };
    let code = DialogBoxIndirectParamW(
        HINSTANCE(GetModuleHandleW(None).unwrap_or_default().0),
        &template.header,
        owner,
        Some(dialog),
        LPARAM(&mut data as *mut _ as isize),
    );
    assert!(code != -1 || !cfg!(test), "Ошибка создания диалога");
    if code == -1 {
        return MessageBoxW(
            owner,
            &HSTRING::from(s),
            w!("КАДР Native"),
            if ask { MB_YESNO | MB_DEFBUTTON2 } else { MB_OK },
        ) == IDYES;
    }
    code == 10
}
unsafe extern "system" fn dialog(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    if msg == WM_INITDIALOG {
        SetWindowLongPtrW(h, GWLP_USERDATA, lp.0);
        let data = &*(lp.0 as *const Prompt);
        let mut m = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(
            MonitorFromWindow(data.owner, MONITOR_DEFAULTTONEAREST),
            &mut m,
        );
        let r = m.rcWork;
        let lines = data
            .message
            .lines()
            .map(|l| 1 + l.chars().count() / 52)
            .sum::<usize>()
            .min(16) as i32;
        let ht = 190 + lines * 22;
        let _ = SetWindowPos(
            h,
            HWND_TOP,
            (r.left + r.right - 550) / 2,
            (r.top + r.bottom - ht) / 2,
            550,
            ht,
            SWP_NOACTIVATE,
        );
        let _ = SetWindowTextW(h, w!("КАДР Native"));
        #[cfg(test)]
        {
            let _ = EndDialog(h, if data.accept { 10 } else { 0 });
        }
        return 1;
    }
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Prompt;
    if ptr.is_null() {
        return 0;
    }
    let d = &mut *ptr;
    let r = size(h);
    let y = r.bottom - 64;
    match msg {
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut paint);
            tile(dc, r, 0x1c1e27, 0x4a5063);
            text(
                dc,
                rect(24, 12, 488, 40),
                if d.ask {
                    "КАДР   ·   Подтверждение"
                } else {
                    "КАДР   ·   Информация"
                },
                18,
                TEXT,
                true,
            );
            fill(dc, rect(24, 55, 502, 1), 0x383c4c);
            let save = SaveDC(dc);
            let _ = IntersectClipRect(dc, 24, 70, 526, y - 14);
            let mut b = rect(24, 70 - d.offset, 492, 100000);
            let font = CreateFontW(-16, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, w!("Segoe UI"));
            SelectObject(dc, font);
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, rgb(TEXT));
            let mut chars: Vec<_> = d.message.encode_utf16().collect();
            let flags = DT_WORDBREAK | DT_NOPREFIX | DT_EDITCONTROL;
            let mut measure = b;
            DrawTextW(dc, &mut chars, &mut measure, flags | DT_CALCRECT);
            d.max = (measure.bottom - measure.top - (y - 84)).max(0);
            DrawTextW(dc, &mut chars, &mut b, flags);
            let _ = RestoreDC(dc, save);
            let _ = DeleteObject(font);
            if d.max > 0 {
                rounded(
                    dc,
                    rect(524, 70 + (y - 114) * d.offset / d.max, 4, 30),
                    SOFT,
                )
            }
            if d.ask {
                let b = rect(262, y, 126, 40);
                rounded(dc, b, if !d.accept { d.accent } else { BTN });
                center(dc, b, "Отмена", 14, TEXT)
            }
            let b = rect(398, y, 128, 40);
            rounded(dc, b, if d.accept { d.accent } else { BTN });
            center(dc, b, if d.ask { "Да" } else { "Закрыть" }, 14, TEXT);
            let _ = EndPaint(h, &paint);
        }
        WM_LBUTTONUP => {
            let (x, py) = (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
            if (y..y + 40).contains(&py) {
                if (398..526).contains(&x) {
                    let _ = EndDialog(h, 10);
                } else if d.ask && (262..388).contains(&x) {
                    let _ = EndDialog(h, 0);
                }
            }
        }
        WM_KEYDOWN if matches!(wp.0, 37 | 39 | 9) => {
            if d.ask {
                d.accept = !d.accept;
                repaint(h)
            }
        }
        WM_MOUSEWHEEL | WM_KEYDOWN if msg == WM_MOUSEWHEEL || matches!(wp.0, 38 | 40) => {
            d.offset = (d.offset
                + if wp.0 == 38 || (wp.0 >> 16) as i16 > 0 {
                    -60
                } else {
                    60
                })
            .clamp(0, d.max);
            repaint(h)
        }
        WM_COMMAND | WM_CLOSE | WM_KEYDOWN if msg != WM_KEYDOWN || matches!(wp.0, 13 | 27 | 32) => {
            let ok = d.accept && msg != WM_CLOSE && matches!(wp.0, 1 | 13 | 32);
            let _ = EndDialog(h, if ok { 10 } else { 0 });
        }
        _ => return 0,
    }
    1
}
#[test]
fn native_prompt_defaults() {
    unsafe {
        assert!(!prompt(HWND::default(), "Проверка отмены", true, BLUE));
        assert!(prompt(HWND::default(), "Проверка информации", false, BLUE));
    }
}
