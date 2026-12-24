// Resident wet paint's textures (see smudge_resident.wgsl), a pixel the four bytes as one word: the
// only kind OpenGL ES lets a shader both read and write (four bytes it doesn't).
@group(0) @binding(3) var grained_tex: texture_storage_2d<r32uint, read_write>;
@group(0) @binding(4) var amount_tex: texture_storage_2d<r32uint, read_write>;
@group(0) @binding(10) var shown_tex: texture_storage_2d<r32uint, read_write>;

fn grained_word(at: vec2<i32>) -> u32 {
    return textureLoad(grained_tex, at).r;
}

fn put_grained_word(at: vec2<i32>, word: u32) {
    textureStore(grained_tex, at, vec4<u32>(word, 0u, 0u, 0u));
}

fn amount_word(at: vec2<i32>) -> u32 {
    return textureLoad(amount_tex, at).r;
}

fn put_amount_word(at: vec2<i32>, word: u32) {
    textureStore(amount_tex, at, vec4<u32>(word, 0u, 0u, 0u));
}

fn shown_word(at: vec2<i32>) -> u32 {
    return textureLoad(shown_tex, at).r;
}

fn put_shown_word(at: vec2<i32>, word: u32) {
    textureStore(shown_tex, at, vec4<u32>(word, 0u, 0u, 0u));
}
