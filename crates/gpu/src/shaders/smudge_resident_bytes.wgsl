// Resident wet paint's textures (see smudge_resident.wgsl), a pixel four bytes.
@group(0) @binding(3) var grained_tex: texture_storage_2d<rgba8unorm, read_write>;
@group(0) @binding(4) var amount_tex: texture_storage_2d<rgba8unorm, read_write>;
@group(0) @binding(10) var shown_tex: texture_storage_2d<rgba8unorm, read_write>;

fn grained_word(at: vec2<i32>) -> u32 {
    return pack4x8unorm(textureLoad(grained_tex, at));
}

fn put_grained_word(at: vec2<i32>, word: u32) {
    textureStore(grained_tex, at, unpack4x8unorm(word));
}

fn amount_word(at: vec2<i32>) -> u32 {
    return pack4x8unorm(textureLoad(amount_tex, at));
}

fn put_amount_word(at: vec2<i32>, word: u32) {
    textureStore(amount_tex, at, unpack4x8unorm(word));
}

fn shown_word(at: vec2<i32>) -> u32 {
    return pack4x8unorm(textureLoad(shown_tex, at));
}

fn put_shown_word(at: vec2<i32>, word: u32) {
    textureStore(shown_tex, at, unpack4x8unorm(word));
}
