use super::*;
use windows::{
    core::{w, Result, PCWSTR},
    Win32::{
        Foundation::HWND as Handle,
        System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER},
        UI::Shell::{
            Common::COMDLG_FILTERSPEC, FileOpenDialog, IFileOpenDialog, FOS_ALLOWMULTISELECT,
            FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
        },
    },
};
use windows_sys::Win32::UI::Controls::Dialogs::*;
pub unsafe fn choose(parent: HWND, dir: bool) -> Result<Vec<PathBuf>> {
    let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
    let mut flags = d.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_ALLOWMULTISELECT;
    if dir {
        flags |= FOS_PICKFOLDERS;
        d.SetTitle(w!("Adicionar pastas"))?
    } else {
        flags |= FOS_FILEMUSTEXIST;
        d.SetFileTypes(&[COMDLG_FILTERSPEC{pszName:w!("Mídia e playlists"),pszSpec:w!("*.mp3;*.wav;*.flac;*.m4a;*.aac;*.wma;*.mp4;*.mkv;*.mov;*.m4v;*.avi;*.wmv;*.asf;*.webm;*.ts;*.m2ts;*.mts;*.mpls;*.bdmv;*.mpg;*.mpeg;*.m2v;*.3gp;*.3g2;*.vob;*.m3u8;*.m3u")},
            COMDLG_FILTERSPEC{pszName:w!("Músicas"),pszSpec:w!("*.mp3;*.wav;*.flac;*.m4a;*.aac;*.wma")},COMDLG_FILTERSPEC{pszName:w!("Vídeos"),pszSpec:w!("*.mp4;*.mkv;*.mov;*.m4v;*.avi;*.wmv;*.asf;*.webm;*.ts;*.m2ts;*.mts;*.mpls;*.bdmv;*.mpg;*.mpeg;*.m2v;*.3gp;*.3g2;*.vob")},COMDLG_FILTERSPEC{pszName:w!("Blu-ray"),pszSpec:w!("*.m2ts;*.mts;*.bdmv;*.mpls")}])?;
    }
    d.SetOptions(flags)?;
    d.Show(Some(Handle(parent)))?;
    let list = d.GetResults()?;
    let mut out = vec![];
    for i in 0..list.GetCount()? {
        let value = list.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
        out.push(PathBuf::from(OsString::from_wide(
            PCWSTR(value.0).as_wide(),
        )));
        CoTaskMemFree(Some(value.0.cast()));
    }
    Ok(out)
}
pub unsafe fn save(parent: HWND) -> Option<PathBuf> {
    let mut buf = vec![0u16; 32768];
    let mut d = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as _,
        hwndOwner: parent,
        lpstrFilter: windows_sys::w!("Playlist M3U8\0*.m3u8\0"),
        lpstrFile: buf.as_mut_ptr(),
        nMaxFile: buf.len() as u32,
        lpstrDefExt: windows_sys::w!("m3u8"),
        Flags: OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    if GetSaveFileNameW(&mut d) == 0 {
        return None;
    }
    Some(PathBuf::from(OsString::from_wide(
        PCWSTR(buf.as_ptr()).as_wide(),
    )))
}
pub unsafe fn subtitle(parent: HWND) -> Option<PathBuf> {
    let mut buf = vec![0u16; 32768];
    let mut d = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as _,
        hwndOwner: parent,
        lpstrFilter: windows_sys::w!("Legendas UTF-8\0*.srt;*.vtt\0"),
        lpstrFile: buf.as_mut_ptr(),
        nMaxFile: buf.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    if GetOpenFileNameW(&mut d) == 0 {
        return None;
    }
    Some(PathBuf::from(OsString::from_wide(
        PCWSTR(buf.as_ptr()).as_wide(),
    )))
}

pub unsafe fn audio(parent: HWND, labels: &[String], selected: Option<usize>) -> Option<usize> {
    let m = CreatePopupMenu();
    for (i, label) in labels.iter().enumerate() {
        AppendMenuW(
            m,
            MF_STRING | if Some(i) == selected { MF_CHECKED } else { 0 },
            i + 1,
            wide(label).as_ptr(),
        );
    }
    let mut p = POINT::default();
    GetCursorPos(&mut p);
    let id = TrackPopupMenu(
        m,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        parent,
        null(),
    );
    DestroyMenu(m);
    (id as usize).checked_sub(1)
}
pub unsafe fn menu(parent: HWND, row: bool) -> i32 {
    let m = CreatePopupMenu();
    let options = if row {
        vec![
            (1, "Reproduzir"),
            (2, "Alternar favorito"),
            (8, "Mostrar só este álbum ou pasta"),
            (3, "Remover da biblioteca"),
        ]
    } else {
        vec![
            (11, "Faixa de áudio…\tA"),
            (12, "Abrir legenda…\tCtrl+L"),
            (13, "Mostrar ou ocultar legenda\tL"),
            (4, "Salvar lista visível em M3U8…"),
            (5, "Ordenar biblioteca…"),
            (9, "Abrir pasta Blu-ray…"),
            (10, "Atualizar capas e dados"),
            (6, "Limpar esta biblioteca…"),
            (7, "Atalhos de teclado     F1"),
        ]
    };
    for (id, s) in options {
        AppendMenuW(m, MF_STRING, id, wide(s).as_ptr());
    }
    let mut p = POINT::default();
    GetCursorPos(&mut p);
    let ans = TrackPopupMenu(
        m,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        parent,
        null(),
    );
    DestroyMenu(m);
    ans
}

pub unsafe fn order(parent: HWND, selected: usize) -> Option<usize> {
    let m = CreatePopupMenu();
    for (i, s) in [
        "Ordem de adição",
        "Data de modificação · recentes primeiro",
        "Data de modificação · antigos primeiro",
        "Nome · A a Z",
        "Nome · Z a A",
        "Álbum ou pasta · ordem das faixas",
    ]
    .iter()
    .enumerate()
    {
        AppendMenuW(
            m,
            MF_STRING | if i == selected { MF_CHECKED } else { 0 },
            i + 1,
            wide(s).as_ptr(),
        );
    }
    let mut p = POINT::default();
    GetCursorPos(&mut p);
    let cmd = TrackPopupMenu(
        m,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        parent,
        null(),
    );
    DestroyMenu(m);
    (cmd as usize).checked_sub(1)
}
