import pytest
from backend.core.file_conversion_rules import get_valid_wheel_actions as actions


@pytest.mark.parametrize("sources,expected", [
    ("PDF", "Compress DOCX PPTX XLSX PNG JPG TXT"),
    ("pdf pdf", "Merge_PDF Compress DOCX PNG JPG TXT"),
    ("png", "Compress JPG WEBP PDF BMP ICO"),
    ("jpg", "Compress PNG WEBP PDF BMP ICO"),
    ("jpeg", "Compress PNG WEBP PDF BMP ICO"),
    ("ico", "Compress PNG JPG WEBP PDF BMP"),
    ("png jpeg bmp", "Merge_PDF Compress PDF JPG PNG WEBP"),
    ("docx", "PDF TXT"), ("pptx", "PDF"), ("xlsx", "PDF"),
    ("pdf ico", "Add_to_Shelf Merge_PDF"), ("pdf exe", "Add_to_Shelf"),
    ("txt", "Add_to_Shelf"), ("mp3", "MP4 WEBM GIF"),
    ("mp4", "MP3 WEBM GIF"), ("webm", "MP4 MP3 GIF"),
    ("wav", "MP4 MP3 WEBM GIF"), ("mkv", "MP4 MP3 WEBM GIF"),
    ("mov", "MP4 MP3 WEBM GIF"),
])
def test_matrix(sources, expected):
    assert actions(["file."+s for s in sources.split()]) == [x.replace("_"," ") for x in expected.split()]


def test_audio_worker(tmp_path):
    import subprocess,sys,json,wave
    from backend.core.paths import ensure_safe_write_path as safe
    from uuid import uuid4
    src=safe(tmp_path/(uuid4().hex+".wav"))
    with wave.open(str(src),"wb") as out:
        out.setparams((1,2,16000,0,"NONE","NONE"))
        out.writeframes(bytes(16000))
    for fmt in ("mp3","mp4","webm","gif"):
        spec=dict(input_path=str(src),target_format=fmt)
        proc=subprocess.run([sys.executable,"-m","backend.workers.media_convert_worker"],
                            input=json.dumps(spec),text=True,capture_output=True,timeout=30)
        result=json.loads(proc.stdout.splitlines()[-1])
        assert result["ok"],result["error"]
        output=safe(result["output_path"])
        try:
            assert output.stat().st_size and output.suffix=="."+fmt
        finally:
            output.unlink(missing_ok=True)
