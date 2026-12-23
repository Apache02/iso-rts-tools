//! How finely a shrunk scene is drawn, without a GPU.

use gfx::shrink::samples;

#[test]
fn a_shrunk_scene_is_drawn_whole_when_it_fits() {
    assert_eq!(samples([1920, 1080], 2, 8192), 2);
    assert_eq!(samples([1000, 700], 4, 8192), 4);
}

#[test]
fn a_scene_too_large_for_the_card_or_the_memory_has_fewer_samples() {
    assert_eq!(samples([1100, 100], 4, 4096), 2, "the longest side");
    assert_eq!(samples([1920, 1080], 4, 16384), 2, "33 million pixels");
    assert_eq!(samples([7680, 4320], 4, 8192), 1);
}
