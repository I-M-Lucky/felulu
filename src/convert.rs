//! File conversion. New files get a free name, so nothing is overwritten.
use image::{DynamicImage, ImageDecoder, ImageFormat};
use std::{fs, path::{Path, PathBuf}, process::Command};

pub const FORMATS: [(&str, &str); 12] = [
    ("PNG", "png"), ("WEBP", "webp"), ("HEIC", "heic"), ("TIFF", "tiff"),
    ("AVIF", "avif"), ("BMP", "bmp"), ("PDF", "pdf"), ("DOCX", "docx"),
    ("XLSX", "xlsx"), ("PPTX", "pptx"), ("TXT", "txt"), ("JPG", "jpg"),
];

pub fn ext(p: &Path) -> String {
    let e = p.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    match e.as_str() { "jpeg" => "jpg".into(), "tif" => "tiff".into(), _ => e }
}

fn kind(e: &str) -> &'static str {
    match e {
        "png" | "jpg" | "webp" | "bmp" | "tiff" | "gif" | "ico" => "image",
        "heic" | "heif" | "avif" => "magick",
        "doc" | "docx" | "rtf" | "odt" | "txt" => "word",
        "xls" | "xlsx" | "csv" | "ods" => "excel",
        "ppt" | "pptx" | "odp" => "slides",
        "pdf" => "pdf",
        _ => "",
    }
}

pub fn can(src: &Path, to: &str) -> bool {
    let from = ext(src);
    from != to && match kind(&from) {
        "image" => !matches!(to, "xlsx" | "txt"),
        "magick" => matches!(to, "png" | "jpg" | "webp" | "bmp" | "tiff" | "pdf"),
        "word" => matches!(to, "pdf" | "docx" | "txt"),
        "excel" => matches!(to, "pdf" | "xlsx" | "txt"),
        "slides" => matches!(to, "pdf" | "pptx"),
        "pdf" => matches!(to, "docx" | "txt"),
        _ => false,
    }
}

pub fn run(src: &Path, to: &str) -> Result<PathBuf, String> {
    let out = crate::fs_ops::unique(src.with_extension(to));
    let from = kind(&ext(src));
    let result = match (from, to) {
        ("image", "docx") => office("word", true, src, &out, to),
        ("image", "pptx") => office("slides", true, src, &out, to),
        ("image", "heic") | ("magick", _) => magick(src, &out),
        ("image", _) => picture(src, &out, to),
        ("pdf", _) => office("word", false, src, &out, to),
        _ => office(from, false, src, &out, to),
    };
    result.map(|_| out)
}

fn picture(src: &Path, out: &Path, to: &str) -> Result<(), String> {
    let text = |e: image::ImageError| e.to_string();
    let mut decoder = image::ImageReader::open(src).map_err(|e| e.to_string())?
        .with_guessed_format().map_err(|e| e.to_string())?
        .into_decoder().map_err(text)?;
    let turn = decoder.orientation().map_err(text)?;
    let mut img = DynamicImage::from_decoder(decoder).map_err(text)?;
    img.apply_orientation(turn);
    match to {
        "jpg" => flat(&img).save_with_format(out, ImageFormat::Jpeg).map_err(text),
        "pdf" => pdf(&flat(&img), out).map_err(|e| e.to_string()),
        _ => {
            let format = ImageFormat::from_extension(to).ok_or("Unknown format")?;
            DynamicImage::ImageRgba8(img.to_rgba8()).save_with_format(out, format).map_err(text)
        }
    }
}

/// Puts transparency on white, for formats without it.
fn flat(img: &DynamicImage) -> DynamicImage {
    let mut rgba = img.to_rgba8();
    for p in rgba.pixels_mut() {
        let a = p[3] as u32;
        for c in 0..3 {
            p[c] = ((p[c] as u32 * a + 255 * (255 - a)) / 255) as u8;
        }
    }
    DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(rgba).to_rgb8())
}

/// A one page PDF holding the picture as a JPEG.
fn pdf(img: &DynamicImage, out: &Path) -> std::io::Result<()> {
    let mut jpg = std::io::Cursor::new(Vec::new());
    img.write_to(&mut jpg, ImageFormat::Jpeg).map_err(std::io::Error::other)?;
    let jpg = jpg.into_inner();
    let (w, h) = (img.width(), img.height());
    let (pw, ph) = (w as f32 * 0.75, h as f32 * 0.75);
    let draw = format!("q {pw} 0 0 {ph} 0 0 cm /I Do Q");
    let mut image = format!("<</Type/XObject/Subtype/Image/Width {w}/Height {h}/ColorSpace/DeviceRGB/BitsPerComponent 8/Filter/DCTDecode/Length {}>>stream\n", jpg.len()).into_bytes();
    image.extend(jpg);
    image.extend(b"\nendstream");
    let objects = [
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(),
        format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 {pw} {ph}]/Resources<</XObject<</I 4 0 R>>>>/Contents 5 0 R>>").into_bytes(),
        image,
        format!("<</Length {}>>stream\n{draw}\nendstream", draw.len()).into_bytes(),
    ];
    let mut data = b"%PDF-1.4\n".to_vec();
    let mut table = String::from("xref\n0 6\n0000000000 65535 f \n");
    for (i, body) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", data.len());
        data.extend(format!("{} 0 obj\n", i + 1).into_bytes());
        data.extend(body);
        data.extend(b"\nendobj\n");
    }
    let start = data.len();
    data.extend(format!("{table}trailer\n<</Size 6/Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n").into_bytes());
    fs::write(out, data)
}

fn quiet(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    c
}

fn magick(src: &Path, out: &Path) -> Result<(), String> {
    let o = quiet("magick").arg(src).arg("-auto-orient").arg(out).output()
        .map_err(|_| "This conversion needs ImageMagick installed (imagemagick.org)".to_string())?;
    if o.status.success() && out.exists() {
        Ok(())
    } else {
        Err(format!("ImageMagick: {}", String::from_utf8_lossy(&o.stderr).trim()))
    }
}

/// Drives Microsoft Office. Paths go through the environment, never into the script text.
fn office(app: &str, picture: bool, src: &Path, out: &Path, to: &str) -> Result<(), String> {
    let script = match app {
        "word" => {
            let code = match to { "pdf" => 17, "txt" => 7, _ => 16 };
            let open = if picture {
                "$d=$a.Documents.Add(); $null=$d.InlineShapes.AddPicture($env:FIN)"
            } else {
                "$d=$a.Documents.Open($env:FIN,$false,$true)"
            };
            format!("$a=New-Object -ComObject Word.Application; $a.DisplayAlerts=0; try {{ {open}; $d.SaveAs2($env:FOUT,{code}); $d.Close($false) }} finally {{ $a.Quit($false) }}")
        }
        "excel" => {
            let save = match to { "pdf" => "$d.ExportAsFixedFormat(0,$env:FOUT)", "txt" => "$d.SaveAs($env:FOUT,42)", _ => "$d.SaveAs($env:FOUT,51)" };
            format!("$a=New-Object -ComObject Excel.Application; $a.DisplayAlerts=$false; try {{ $d=$a.Workbooks.Open($env:FIN,0,$true); {save}; $d.Close($false) }} finally {{ $a.Quit() }}")
        }
        _ => {
            let code = if to == "pdf" { 32 } else { 24 };
            let open = if picture {
                "$d=$a.Presentations.Add(0); $s=$d.Slides.Add(1,12); $p=$s.Shapes.AddPicture($env:FIN,0,-1,0,0); $p.LockAspectRatio=-1; $w=$d.PageSetup.SlideWidth; $h=$d.PageSetup.SlideHeight; $p.Width=$w; if($p.Height -gt $h){$p.Height=$h}; $p.Left=($w-$p.Width)/2; $p.Top=($h-$p.Height)/2"
            } else {
                "$d=$a.Presentations.Open($env:FIN,-1,0,0)"
            };
            // PowerPoint is shared, so only quit if nothing else is open.
            format!("$a=New-Object -ComObject PowerPoint.Application; try {{ {open}; $d.SaveAs($env:FOUT,{code}); $d.Close() }} finally {{ if($a.Presentations.Count -eq 0){{$a.Quit()}} }}")
        }
    };
    let o = quiet("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &format!("$ErrorActionPreference='Stop'; {script}")])
        .env("FIN", src).env("FOUT", out)
        .output().map_err(|e| e.to_string())?;
    if o.status.success() && out.exists() || !picture && libre(src, out, to) {
        Ok(())
    } else {
        Err("Conversion failed. Install Microsoft Office or the free LibreOffice (libreoffice.org)".into())
    }
}

/// The free fallback when Office is missing.
fn libre(src: &Path, out: &Path, to: &str) -> bool {
    let installed = r"C:\Program Files\LibreOffice\program\soffice.exe";
    let program = if Path::new(installed).exists() { installed } else { "soffice" };
    let temp = std::env::temp_dir().join(format!("felulu-{}", std::process::id()));
    let kind_out = match (ext(src).as_str(), to) {
        ("xls" | "xlsx" | "ods", "txt") => "csv",
        _ => to,
    };
    let mut c = quiet(program);
    c.arg("--headless");
    if ext(src) == "pdf" {
        c.arg("--infilter=writer_pdf_import");
    }
    let ran = c.args(["--convert-to", kind_out, "--outdir"]).arg(&temp).arg(src)
        .status().is_ok_and(|s| s.success());
    let made = temp.join(src.file_stem().unwrap_or_default()).with_extension(kind_out);
    let ok = ran && fs::copy(&made, out).is_ok();
    let _ = fs::remove_dir_all(temp);
    ok
}
