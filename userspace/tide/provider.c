/* Optional BearSSL ABI adapter. All I/O runs through tide. */
#include <bearssl.h>
#include <string.h>

#include "roots.h"
_Static_assert(TAs_NUM > 0 && TAs_NUM <= 512, "invalid trust store size");

/* BearSSL retains pointers into this frame. Keep it fixed across requests. */
struct connection {
    br_ssl_client_context client;
    br_x509_minimal_context verifier;
    unsigned char buffer[BR_SSL_BUFSIZE_MONO];
};

_Static_assert(sizeof(struct connection) <= 32768 && _Alignof(struct connection)<=8, "TLS storage");
extern int tide_session(const void *, struct connection *);

int with_tls(const void *env, unsigned count) {
    struct connection tls[count];
    return tide_session(env, tls);
}

struct connection *tls_slot(struct connection *pool, unsigned i) {
    return pool + i;
}

int tls_start(struct connection *tls, const char *name, uint64_t now, const void *seed) {
    for (size_t i = 0; i < TAs_NUM; i++) {
        if (!(TAs[i].flags & BR_X509_TA_CA))
            return 45;
    }
    br_ssl_client_init_full(&tls->client, &tls->verifier, TAs, TAs_NUM);
    br_ssl_engine_set_versions(&tls->client.eng, BR_TLS12, BR_TLS12);
    const uint16_t suites[] = {
        BR_TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256,
        BR_TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256
    };
    br_ssl_engine_set_suites(&tls->client.eng, suites, 2);
    br_x509_minimal_set_time(&tls->verifier, 719528 + now / 86400, now % 86400);
    br_ssl_engine_set_buffer(&tls->client.eng, tls->buffer, sizeof tls->buffer, 0);
    br_ssl_engine_inject_entropy(&tls->client.eng, seed, 32);
    if (!br_ssl_client_reset(&tls->client, name, 0))
        return 46;
    return 0;
}

unsigned tls_state(struct connection *tls) {
    if (br_ssl_engine_last_error(&tls->client.eng)) return 0;
    return br_ssl_engine_current_state(&tls->client.eng);
}

void tls_close(struct connection *tls) {
    br_ssl_engine_close(&tls->client.eng);
}

/* Borrow one engine buffer until the corresponding acknowledgement. */
unsigned char *tls_buffer(struct connection *tls, unsigned op, size_t *len) {
    br_ssl_engine_context *e = &tls->client.eng;
    switch (op) {
    case BR_SSL_SENDREC: return br_ssl_engine_sendrec_buf(e, len);
    case BR_SSL_RECVREC: return br_ssl_engine_recvrec_buf(e, len);
    case BR_SSL_SENDAPP: return br_ssl_engine_sendapp_buf(e, len);
    default: return br_ssl_engine_recvapp_buf(e, len);
    }
}

void tls_ack(struct connection *tls, unsigned op, size_t len) {
    br_ssl_engine_context *e = &tls->client.eng;
    switch (op) {
    case BR_SSL_SENDREC: br_ssl_engine_sendrec_ack(e, len); break;
    case BR_SSL_RECVREC: br_ssl_engine_recvrec_ack(e, len); break;
    case BR_SSL_SENDAPP:
        br_ssl_engine_sendapp_ack(e, len);
        br_ssl_engine_flush(e, 0);
        break;
    default: br_ssl_engine_recvapp_ack(e, len);
    }
}

size_t strlen(const char *s) {
    size_t n = 0;
    while (s[n]) n++;
    return n;
}
