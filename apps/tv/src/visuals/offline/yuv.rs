//! Turns the screen into Y′CbCr 4:2:0 as NV12 on the GPU, so a frame read
//! back and piped to ffmpeg is 1.5 bytes a pixel instead of 4, and ffmpeg
//! has no RGB to convert.
//!
//! What limits a film here is moving frames: the P104-100 sits on a PCIe
//! 1.0 x4 link, about 0.8 GB/s, so 1080p RGBA reads back at about 90 frames
//! a second at most, and NV12 at about 240.
//!
//! The bytes come out in NV12's order, as one RGBA8 texture a quarter of
//! the width wide and one and a half heights tall, each texel the next four
//! bytes: the Y plane, top row first, then the Cb Cr pairs, half the size
//! each way. BT.709, limited range (Y 16-235, Cb and Cr 16-240), for
//! `-pix_fmt nv12 -color_range tv -colorspace bt709`.

use glow::HasContext;

const VERTEX: &str = "#version 300 es
void main() {
  vec2 corner = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
  gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);
}
";

const FRAGMENT: &str = "#version 300 es
precision highp float;
precision highp int;
uniform highp sampler2D uScreen;
uniform int uWidth;
uniform int uHeight;
out vec4 fragColor;

const vec3 LUMA = vec3(0.2126, 0.7152, 0.0722);

// A pixel, counting rows from the top (GL's run from the bottom).
vec3 rgb(ivec2 p) {
  return texelFetch(uScreen, ivec2(p.x, uHeight - 1 - p.y), 0).rgb;
}

float byteAt(int n) {
  int area = uWidth * uHeight;
  if (n < area) {
    vec3 c = rgb(ivec2(n % uWidth, n / uWidth));
    return (16.0 + 219.0 * dot(c, LUMA)) / 255.0;
  }
  // The chroma plane: Cb and Cr in turn, a pair per 2 x 2 pixels.
  int m = n - area;
  int pair = m / 2;
  int halfWidth = uWidth / 2;
  int x = (pair % halfWidth) * 2;
  int y = (pair / halfWidth) * 2;
  // Sited as H.264 expects (left): on the even column, between the two
  // rows, so a [1 2 1] filter across and the rows' mean down.
  int left = max(x - 1, 0);
  int right = min(x + 1, uWidth - 1);
  vec3 c = vec3(0.0);
  for (int row = y; row < y + 2; row++) {
    c += rgb(ivec2(left, row)) + 2.0 * rgb(ivec2(x, row)) + rgb(ivec2(right, row));
  }
  c /= 8.0;
  float luma = dot(c, LUMA);
  float v = m % 2 == 0 ? (c.b - luma) / 1.8556 : (c.r - luma) / 1.5748;
  return (128.0 + 224.0 * v) / 255.0;
}

void main() {
  ivec2 t = ivec2(gl_FragCoord.xy);
  int base = t.y * uWidth + t.x * 4;
  fragColor = vec4(byteAt(base), byteAt(base + 1), byteAt(base + 2), byteAt(base + 3));
}
";

pub struct Yuv {
    program: glow::Program,
    vao: glow::VertexArray,
    pub framebuffer: glow::Framebuffer,
    texture: glow::Texture,
    /// The packed texture's size.
    pub width: u32,
    pub height: u32,
}

impl Yuv {
    /// For a `width` × `height` screen: the width a multiple of 4 and the
    /// height even.
    pub unsafe fn new(gl: &glow::Context, width: u32, height: u32) -> Result<Self, String> {
        if !width.is_multiple_of(4) || !height.is_multiple_of(2) {
            return Err(format!(
                "--format nv12 needs a width that is a multiple of 4 and an even height, not {width}x{height}"
            ));
        }
        unsafe {
            let program = gl.create_program()?;
            for (kind, source) in [
                (glow::VERTEX_SHADER, VERTEX),
                (glow::FRAGMENT_SHADER, FRAGMENT),
            ] {
                let shader = gl.create_shader(kind)?;
                gl.shader_source(shader, source);
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    return Err(format!("yuv shader: {}", gl.get_shader_info_log(shader)));
                }
                gl.attach_shader(program, shader);
                gl.delete_shader(shader);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(format!("yuv program: {}", gl.get_program_info_log(program)));
            }
            let (packed_width, packed_height) = (width / 4, height * 3 / 2);
            let texture = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.tex_storage_2d(
                glow::TEXTURE_2D,
                1,
                glow::RGBA8,
                packed_width as i32,
                packed_height as i32,
            );
            gl.bind_texture(glow::TEXTURE_2D, None);
            let framebuffer = gl.create_framebuffer()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(texture),
                0,
            );
            if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                return Err("the yuv framebuffer is incomplete".to_owned());
            }
            gl.use_program(Some(program));
            let set = |name: &str, value: i32| {
                let at = gl.get_uniform_location(program, name);
                gl.uniform_1_i32(at.as_ref(), value);
            };
            set("uScreen", 0);
            set("uWidth", width as i32);
            set("uHeight", height as i32);
            gl.use_program(None);
            Ok(Self {
                program,
                vao: gl.create_vertex_array()?,
                framebuffer,
                texture,
                width: packed_width,
                height: packed_height,
            })
        }
    }

    /// Convert `screen` (the RGBA screen's texture) into the packed one.
    pub unsafe fn convert(&self, gl: &glow::Context, screen: glow::Texture) {
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.framebuffer));
            gl.viewport(0, 0, self.width as i32, self.height as i32);
            gl.disable(glow::BLEND);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::SCISSOR_TEST);
            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.vao));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(screen));
            gl.bind_sampler(0, None);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.bind_vertex_array(None);
            gl.use_program(None);
        }
    }

    pub fn delete(self, gl: &glow::Context) {
        unsafe {
            gl.delete_program(self.program);
            gl.delete_vertex_array(self.vao);
            gl.delete_framebuffer(self.framebuffer);
            gl.delete_texture(self.texture);
        }
    }
}
