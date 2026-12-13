use super::*;
use image::{Rgb, RgbImage};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GdiFlush, IntersectClipRect, RestoreDC, SaveDC, ScreenToClient,
    SelectObject, SetViewportOrgEx,
};

#[test]
fn window_paints_owned_controls_in_both_themes() {
    run(Vec::new(), true).unwrap();
}

pub(super) fn check_painted_window(mut app: App) -> io::Result<()> {
    app.command(OPERATION_TABS[0], 0)?;
    app.files = ["IMG_481.jpg", "IMG_482.jpg", "IMG_486.jpg"]
        .map(|name| PathBuf::from("C:/Фото").join(name))
        .to_vec();
    app.marked.clear();
    send(app.controls[&MODE], CB_SETCURSEL, 8, 0);
    app.mode_changed();
    app.command(NUMBERING_TABS[1].0, 0)?;
    set_text(app.parameters[1], "Экспедиция_");
    app.refresh_queue();
    app.update_rename_preview();
    if app.proposed_names.get(&app.files[0]).map(String::as_str) != Some("Экспедиция_001.jpg")
    {
        return Err(io::Error::other(
            "Предпросмотр нумерации не совпадает с правилом",
        ));
    }
    set_text(app.number_fields[0], "7");
    app.command(NUMBERING_TABS[2].0, 0)?;
    app.command(DATE_FORMATS[1].0, 0)?;
    if text(app.number_fields[0]) != "1"
        || !matches!(
            app.rule(&app.parameters.map(text))?,
            Rule::DatedSequence {
                day_first: true,
                ..
            }
        )
    {
        return Err(io::Error::other(
            "Параметры нумерации с датой не восстановлены",
        ));
    }
    app.command(NUMBERING_TABS[1].0, 0)?;
    if text(app.number_fields[0]) != "7" || text(app.parameters[1]) != "Экспедиция_" {
        return Err(io::Error::other(
            "Параметры нумерации с префиксом не восстановлены",
        ));
    }
    set_text(app.number_fields[0], "1");
    app.update_rename_preview();
    let window = app.window;
    let combo = app.controls[&MODE];
    app.change_style(appearance::Mode::Dark, 96)?;
    let state = Box::new(WindowState {
        app: RefCell::new(app),
        incoming: RefCell::new(Vec::new()),
    });
    unsafe {
        SetWindowLongPtrW(
            window,
            GWLP_USERDATA,
            &*state as *const WindowState as isize,
        );
        SetWindowPos(
            window,
            null_mut(),
            0,
            0,
            1080,
            650,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    let result = (|| {
        for (mode, file, background, field) in [
            (
                appearance::Mode::Dark,
                "multifora-dark.png",
                [25, 27, 32],
                [43, 48, 57],
            ),
            (
                appearance::Mode::Light,
                "multifora-light.png",
                [243, 245, 248],
                [230, 234, 240],
            ),
        ] {
            state.app.borrow_mut().change_style(mode, 96)?;
            let picture = render(window)?;
            let mut bounds = RECT::default();
            unsafe { GetWindowRect(combo, &mut bounds) };
            let mut position = windows_sys::Win32::Foundation::POINT {
                x: bounds.right,
                y: bounds.top,
            };
            unsafe { ScreenToClient(window, &mut position) };
            if let Some(directory) = std::env::var_os("MULTIFORA_TEST_SCREENSHOTS") {
                picture
                    .save(PathBuf::from(directory).join(file))
                    .map_err(io::Error::other)?;
            }
            if *picture.get_pixel(4, 195) != Rgb(background)
                || *picture.get_pixel((position.x - 30) as u32, (position.y + 6) as u32)
                    != Rgb(field)
            {
                return Err(io::Error::other(format!(
                    "Некорректная отрисовка фона или поля выбора в {file}"
                )));
            }
        }
        let (settings_visible, queue, file_count) = {
            let mut app = state.app.borrow_mut();
            app.change_style(appearance::Mode::Dark, 96)?;
            app.command(SETTINGS, 0)?;
            (app.pages.selected(SETTINGS), app.queue, app.files.len())
        };
        let visible =
            |control| unsafe { GetWindowLongW(control, GWL_STYLE) } as u32 & WS_VISIBLE != 0;
        if !settings_visible || visible(queue) {
            return Err(io::Error::other("Настройки не заменили рабочую область"));
        }
        if let Some(directory) = std::env::var_os("MULTIFORA_TEST_SCREENSHOTS") {
            render(window)?
                .save(PathBuf::from(directory).join("multifora-settings.png"))
                .map_err(io::Error::other)?;
        }
        {
            let mut app = state.app.borrow_mut();
            app.command(HELP, 0)?;
            if !app.pages.selected(HELP) || visible(queue) {
                return Err(io::Error::other("Справка не заменила рабочую область"));
            }
            app.command(OPERATION_TABS[0], 0)?;
            if app.pages.active() || !visible(queue) || app.files.len() != file_count {
                return Err(io::Error::other(
                    "Очередь не восстановилась после выхода из справки",
                ));
            }
            app.files.clear();
            app.refresh_queue();
            app.command(OPERATION_TABS[2], 0)?;
            if !visible(app.grid.window)
                || grid_command(VK_LEFT, true) != Some(PREVIOUS_PAGE)
                || grid_command(VK_RIGHT, true) != Some(NEXT_PAGE)
            {
                return Err(io::Error::other("Проверка сетки и клавиатуры не пройдена"));
            }
            app.files = preview::check_page_order(&mut app.grid)?;
            app.refresh_queue();
            app.change_style(appearance::Mode::Dark, 144)?;
            app.change_style(appearance::Mode::Dark, 96)?;
        }
        if let Some(directory) = std::env::var_os("MULTIFORA_TEST_SCREENSHOTS") {
            render(window)?
                .save(PathBuf::from(directory).join("multifora-merge.png"))
                .map_err(io::Error::other)?;
        }
        Ok(())
    })();
    unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, 0) };
    result
}

fn render(window: HWND) -> io::Result<RgbImage> {
    let mut area = RECT::default();
    unsafe { GetClientRect(window, &mut area) };
    let (width, height) = (area.right, area.bottom);
    let dc = unsafe { CreateCompatibleDC(null_mut()) };
    if dc.is_null() {
        return Err(io::Error::last_os_error());
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = null_mut();
    let bitmap = unsafe { CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
    if bitmap.is_null() || bits.is_null() {
        unsafe { DeleteDC(dc) };
        return Err(io::Error::last_os_error());
    }
    let previous = unsafe { SelectObject(dc, bitmap) };
    send(window, WM_PRINTCLIENT, dc as WPARAM, PRF_CLIENT as LPARAM);
    let mut child = unsafe { GetWindow(window, GW_CHILD) };
    while !child.is_null() {
        if unsafe { GetWindowLongW(child, GWL_STYLE) } as u32 & WS_VISIBLE != 0 {
            let mut rect = RECT::default();
            unsafe { GetWindowRect(child, &mut rect) };
            let mut origin = windows_sys::Win32::Foundation::POINT {
                x: rect.left,
                y: rect.top,
            };
            unsafe { ScreenToClient(window, &mut origin) };
            let matching = unsafe { SaveDC(dc) };
            unsafe {
                SetViewportOrgEx(dc, origin.x, origin.y, null_mut());
                IntersectClipRect(dc, 0, 0, rect.right - rect.left, rect.bottom - rect.top);
            }
            send(
                child,
                WM_PRINT,
                dc as WPARAM,
                (PRF_CLIENT | PRF_NONCLIENT | PRF_CHILDREN) as LPARAM,
            );
            unsafe { RestoreDC(dc, matching) };
        }
        child = unsafe { GetWindow(child, GW_HWNDNEXT) };
    }
    unsafe { GdiFlush() };
    let pixels =
        unsafe { std::slice::from_raw_parts(bits.cast::<[u8; 4]>(), (width * height) as usize) };
    let picture = RgbImage::from_fn(width as u32, height as u32, |x, y| {
        let [b, g, r, _] = pixels[(y * width as u32 + x) as usize];
        Rgb([r, g, b])
    });
    unsafe {
        SelectObject(dc, previous);
        DeleteObject(bitmap);
        DeleteDC(dc);
    }
    Ok(picture)
}
