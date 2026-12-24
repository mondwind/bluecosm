struct Circle {
    // Where it starts and how far it has come, in pixels of the picture
    center: vec2<f32>,
    radius: f32,
    unused: f32,
}

@group(0) @binding(0) var<uniform> circle: Circle;
@group(0) @binding(1) var before: texture_2d<f32>;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) place: vec2<f32>,
}

@vertex
fn corners(@builtin(vertex_index) index: u32) -> Corner {
    // One triangle that covers everything
    let place = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var corner: Corner;
    corner.position = vec4<f32>(place.x * 2.0 - 1.0, 1.0 - place.y * 2.0, 0.0, 1.0);
    corner.place = place;
    return corner;
}

fn place(corner: Corner) -> vec2<f32> {
    return corner.place * vec2<f32>(textureDimensions(before));
}

fn outside(corner: Corner) -> f32 {
    return clamp(distance(place(corner), circle.center) - circle.radius, 0.0, 1.0);
}

@fragment
fn clear(corner: Corner) -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 0.0, 0.0, outside(corner));
}

@fragment
fn paint(corner: Corner) -> @location(0) vec4<f32> {
    let last = vec2<f32>(textureDimensions(before)) - 1.0;
    let pixel = vec2<i32>(clamp(place(corner), vec2<f32>(0.0), last));
    return textureLoad(before, pixel, 0) * outside(corner);
}
