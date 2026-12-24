/* Only the codec-specific C structures live here. Rust owns each instance,
 * enforces packet and output limits and serializes access through the MFT. */
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <vorbis/codec.h>
#include <vpx/vp8dx.h>
#include <vpx/vpx_decoder.h>

typedef struct {
    vpx_codec_ctx_t ctx;
    vpx_codec_iface_t *iface;
    vpx_codec_dec_cfg_t cfg;
    int active;
    int need_key;
} Video;

int pulso_vpx_reset(Video *v) {
    if (v->active) vpx_codec_destroy(&v->ctx);
    memset(&v->ctx, 0, sizeof(v->ctx));
    v->active = vpx_codec_dec_init(&v->ctx, v->iface, &v->cfg, 0) == VPX_CODEC_OK;
    v->need_key = 1;
    return v->active;
}

Video *pulso_vpx_new(int vp9, unsigned width, unsigned height, unsigned threads) {
    Video *v = (Video *)calloc(1, sizeof(Video));
    if (!v) return NULL;
    v->iface = vp9 ? vpx_codec_vp9_dx() : vpx_codec_vp8_dx();
    v->cfg.threads = threads;
    v->cfg.w = width;
    v->cfg.h = height;
    if (!pulso_vpx_reset(v)) { free(v); return NULL; }
    return v;
}

void pulso_vpx_free(Video *v) {
    if (v->active) vpx_codec_destroy(&v->ctx);
    free(v);
}

/* One WebM block per call. A reference-only frame needs no presentation. */
int pulso_vpx_decode(Video *v, const uint8_t *data, unsigned n, uint8_t *out, unsigned capacity) {
    const unsigned w = v->cfg.w, h = v->cfg.h;
    if (!v->active || !n || (uint64_t)w*h*3/2 > capacity) return -1;
    if (v->need_key) {
        vpx_codec_stream_info_t info = {0};
        info.sz = sizeof(info);
        if (vpx_codec_peek_stream_info(v->iface, data, n, &info) || !info.is_kf) return 0;
        if (info.w != w || info.h != h) return -1;
        v->need_key = 0;
    }
    if (vpx_codec_decode(&v->ctx, data, n, NULL, 0)) return -1;
    vpx_codec_iter_t it = NULL;
    const vpx_image_t *img = vpx_codec_get_frame(&v->ctx, &it);
    if (!img) return 0;
    if (img->fmt != VPX_IMG_FMT_I420 || img->d_w != w || img->d_h != h) return -1;
    for (unsigned y = 0; y < h; ++y) {
        memcpy(out, img->planes[0] + (ptrdiff_t)y*img->stride[0], w);
        out += w;
    }
    for (unsigned y = 0; y < h/2; ++y) {
        const uint8_t *u = img->planes[1] + (ptrdiff_t)y*img->stride[1];
        const uint8_t *b = img->planes[2] + (ptrdiff_t)y*img->stride[2];
        for (unsigned x = 0; x < w/2; ++x) {
            out[x*2] = u[x];
            out[x*2+1] = b[x];
        }
        out += w;
    }
    return (int)(w*h*3/2);
}

typedef struct {
    vorbis_info info;
    vorbis_comment comment;
    vorbis_dsp_state dsp;
    vorbis_block block;
    int ready;
    int64_t packet;
} Audio;

void pulso_vorbis_free(Audio *a) {
    if (a->ready >= 2) vorbis_block_clear(&a->block);
    if (a->ready >= 1) vorbis_dsp_clear(&a->dsp);
    vorbis_comment_clear(&a->comment);
    vorbis_info_clear(&a->info);
    free(a);
}

Audio *pulso_vorbis_new(const uint8_t *data, unsigned n, unsigned rate, unsigned channels) {
    /* Windows VORBISFORMAT2: six little-endian DWORDs, then three packets. */
    uint32_t hdr[6];
    if (n < sizeof(hdr)) return NULL;
    memcpy(hdr, data, sizeof(hdr));
    if (hdr[0] != channels || hdr[1] != rate || channels < 1 || channels > 2) return NULL;
    data += sizeof(hdr);
    n -= sizeof(hdr);
    Audio *a = (Audio *)calloc(1, sizeof(Audio));
    if (!a) return NULL;
    vorbis_info_init(&a->info);
    vorbis_comment_init(&a->comment);
    for (int i = 0; i < 3; ++i) {
        unsigned size = hdr[3+i];
        if (!size || size > n) goto fail;
        ogg_packet op = {0};
        op.b_o_s = i == 0;
        op.packetno = i;
        op.packet = (unsigned char *)data;
        op.bytes = (long)size;
        if (vorbis_synthesis_headerin(&a->info, &a->comment, &op)) goto fail;
        if (a->info.channels != (int)channels || a->info.rate != (long)rate) goto fail;
        n -= size;
        data += size;
    }
    if (vorbis_synthesis_init(&a->dsp, &a->info)) goto fail;
    a->ready = 1;
    if (vorbis_block_init(&a->dsp, &a->block)) goto fail;
    a->ready = 2;
    a->packet = 3;
    return a;
fail:
    pulso_vorbis_free(a);
    return NULL;
}

int pulso_vorbis_reset(Audio *a) {
    a->packet = 3;
    return vorbis_synthesis_restart(&a->dsp) == 0;
}

int pulso_vorbis_decode(Audio *a, const uint8_t *data, unsigned n, uint8_t *out, unsigned capacity) {
    ogg_packet op = {0};
    op.packet = (unsigned char *)data;
    op.bytes = (long)n;
    op.packetno = a->packet++;
    op.granulepos = -1;
    if (vorbis_synthesis(&a->block, &op) || vorbis_synthesis_blockin(&a->dsp, &a->block)) return -1;
    float **pcm = NULL;
    int count = vorbis_synthesis_pcmout(&a->dsp, &pcm);
    if (count < 0 || (unsigned)count > capacity/4) return -1;
    for (int i = 0; i < count; ++i) {
        for (int ch = 0; ch < 2; ++ch) {
            float s = pcm[ch % a->info.channels][i];
            int16_t value = s >= 1 ? 32767 : s <= -1 ? -32768 : s == s ? (int16_t)(s*32767) : 0;
            memcpy(out, &value, 2);
            out += 2;
        }
    }
    if (count && vorbis_synthesis_read(&a->dsp, count)) return -1;
    return count*4;
}
