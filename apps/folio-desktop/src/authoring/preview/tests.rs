use super::*;
use std::path::Path;

    #[test]
    fn extract_remote_image_urls_should_find_unique_http_urls() {
        let md = "![a](https://example.com/a.png)\n![b](./local.png)\n![c](https://example.com/a.png \"title\")\n![d](http://example.com/d.jpg)";
        let urls = extract_remote_image_urls(md);
        assert_eq!(
            urls,
            vec![
                "https://example.com/a.png".to_owned(),
                "http://example.com/d.jpg".to_owned()
            ]
        );
    }

    #[test]
    fn strip_pandoc_image_attrs_should_remove_attrs_outside_code_fences() {
        let md = "![Logo](a.png){width=65%}\n```md\n![Keep](b.png){width=50%}\n```\n";
        let cleaned = strip_pandoc_image_attrs(md);
        assert_eq!(
            cleaned,
            "![Logo](a.png)\n```md\n![Keep](b.png){width=50%}\n```\n"
        );
    }

    #[test]
    fn parse_markdown_segments_should_center_div_and_convert_html_img() {
        let md = "<div align=\"center\">\n\n<img src=\"../assets/logo.png\" alt=\"UPC Logo\" width=\"150px\">\n\n# UPC\n</div>\n";
        let segs = parse_markdown_segments(md);
        assert_eq!(segs.len(), 2);
        assert!(matches!(
            &segs[0],
            MarkdownSegment::CenteredImage { src, width_px }
                if src == "../assets/logo.png" && *width_px == Some(150)
        ));
        match &segs[1] {
            MarkdownSegment::CenteredMarkdown(text) => {
                assert!(text.contains("# UPC"));
            }
            _ => panic!("expected CenteredMarkdown segment"),
        }
    }

    #[test]
    fn parse_markdown_segments_should_split_raw_html_and_detect_centering() {
        let md = "Intro\n\n```{=html}\n<p align=\"center\"><img src=\"a.png\" /></p>\n```\n";
        let segs = parse_markdown_segments(md);
        assert_eq!(segs.len(), 2);
        assert!(matches!(&segs[1], MarkdownSegment::HtmlBlock(h) if is_centered_html(h)));
        assert!(!is_centered_html("<p>plain</p>"));
    }

    #[test]
    fn parse_markdown_segments_should_split_raw_typst_blocks_only() {
        let md = "# Title\n\n```{=typst}\n#align(center)[Hi]\n```\n\n```typst\n#let x = 1\n```\n";
        let segs = parse_markdown_segments(md);
        assert_eq!(segs.len(), 3);
        assert!(matches!(segs[0], MarkdownSegment::Markdown(_)));
        assert!(matches!(segs[1], MarkdownSegment::TypstBlock { .. }));
        assert!(matches!(segs[2], MarkdownSegment::Markdown(_)));
    }

    #[test]
    fn parse_markdown_segments_should_preserve_unclosed_fence_as_markdown() {
        let md = "Intro\n```{=typst}\n#image(\"a.png\")";
        let segs = parse_markdown_segments(md);
        assert_eq!(segs.len(), 2);
        assert!(matches!(segs[1], MarkdownSegment::Markdown(_)));
    }

    #[test]
    fn resolve_markdown_image_path_should_handle_file_uri_and_relative_paths() {
        assert_eq!(
            resolve_markdown_image_path("https://example.com/x.png", None, None),
            None
        );
        assert_eq!(
            resolve_markdown_image_path("file:///tmp/photo.png", None, None),
            Some(PathBuf::from("/tmp/photo.png"))
        );
        assert_eq!(
            resolve_markdown_image_path("img/pic.png", Some(Path::new("/docs/guide")), None),
            Some(PathBuf::from("/docs/guide/img/pic.png"))
        );
    }
