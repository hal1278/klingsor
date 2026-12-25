/* Decodes LNAV frames with MRTKLIB and compares them with the RINEX records they encode.
 * Built and run by run.sh; the frames come from the klingsor-rinex example `lnav_frames`. */
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "mrtklib/mrtk_bits.h"
#include "mrtklib/mrtk_const.h"
#include "mrtklib/mrtk_foundation.h"
#include "mrtklib/mrtk_nav.h"
#include "mrtklib/mrtk_rcvraw.h"
#include "mrtklib/mrtk_rinex.h"
#include "mrtklib/mrtk_sys.h"
#include "mrtklib/mrtk_time.h"

#define NWORD 50
#define NREAL 19
#define WEEK 604800.0
/* Half an LSB, plus the rounding of the 13-digit RINEX values and of double arithmetic. */
#define MAX_ERROR_LSB 0.501

static const char *const real_names[NREAL] = {
    "f0", "f1", "f2", "tgd", "crs", "deln", "m0", "cuc", "e", "cus",
    "sqrt_a", "cic", "omg0", "cis", "i0", "crc", "omg", "omgd", "idot"};

static double max_error[NREAL];
static long failures;

static void real_fields_in_lsb(const eph_t *eph, double v[NREAL]) {
    const double rad = SC2RAD * P2_31, rate = SC2RAD * P2_43;
    const double values[NREAL] = {
        eph->f0 / P2_31, eph->f1 / P2_43, eph->f2 / P2_55, eph->tgd[0] / P2_31, eph->crs / P2_5,
        eph->deln / rate, eph->M0 / rad, eph->cuc / P2_29, eph->e / P2_33, eph->cus / P2_29,
        sqrt(eph->A) / P2_19, eph->cic / P2_29, eph->OMG0 / rad, eph->cis / P2_29, eph->i0 / rad,
        eph->crc / P2_5, eph->omg / rad, eph->OMGd / rate, eph->idot / rate};
    memcpy(v, values, sizeof(values));
}

static void check(int ok, const char *frame, const char *what) {
    if (!ok) {
        failures++;
        fprintf(stderr, "mismatch: %s: %s\n", frame, what);
    }
}

/* MRTKLIB resolves the 10-bit week with the CPU time, so weeks are compared modulo 1024. */
static int same_broadcast_time(gtime_t a, gtime_t b, double period) {
    return fabs(remainder(timediff(a, b), period)) < 1e-6;
}

static void compare_ephemeris(const eph_t *dec, const eph_t *src, gtime_t start, const char *id) {
    int sys = satsys(src->sat, NULL);
    /* decode_frame: 4.0 for a clear fit flag, 0.0 for a set one.
     * readrnx: GPS hours; QZSS 1.0 for a clear flag, 2.0 for a set one. */
    int extended = sys == SYS_GPS ? src->fit > 4.0 : src->fit > 1.0;

    check(dec->iode == src->iode, id, "iode");
    check(dec->iodc == src->iodc, id, "iodc");
    check(dec->sva == src->sva, id, "sva");
    check(dec->svh == src->svh, id, "svh");
    check(dec->code == src->code, id, "code");
    /* QZSS fixes the flag to 1; readrnx reads a blank field as 0. */
    check(dec->flag == (sys == SYS_QZS ? 1 : src->flag), id, "flag");
    check((dec->fit == 0.0) == extended, id, "fit");
    check(same_broadcast_time(dec->toe, src->toe, 1024 * WEEK), id, "toe");
    /* decode_frame assigns toc to the week of toe; the message only carries its time of week. */
    check(same_broadcast_time(dec->toc, src->toc, WEEK), id, "toc");
    /* decode_frame reports the end of subframe 1 (its TOW count) as ttr. */
    check(same_broadcast_time(dec->ttr, timeadd(start, 6.0), 1024 * WEEK), id, "week or tow");

    double d[NREAL], s[NREAL];
    real_fields_in_lsb(dec, d);
    real_fields_in_lsb(src, s);
    for (int i = 0; i < NREAL; i++) {
        double error = fabs(d[i] - s[i]);
        max_error[i] = fmax(max_error[i], error);
        check(error <= MAX_ERROR_LSB, id, real_names[i]);
    }
}

/* Subframes 4 and 5 must leave the almanac, ionosphere, and UTC outputs untouched. */
static void check_no_side_data(const uint8_t *buff, const char *id) {
    static alm_t alm[MAXSAT], untouched_alm[MAXSAT];
    double ion[8], utc[8], untouched[8];
    memset(alm, 0x5A, sizeof(alm));
    memset(untouched_alm, 0x5A, sizeof(untouched_alm));
    memset(ion, 0x5A, sizeof(ion));
    memset(utc, 0x5A, sizeof(utc));
    memset(untouched, 0x5A, sizeof(untouched));

    check(!decode_frame(buff, NULL, alm, NULL, NULL), id, "almanac decoded");
    check(!decode_frame(buff, NULL, NULL, ion, NULL), id, "ionosphere decoded");
    check(!decode_frame(buff, NULL, NULL, NULL, utc), id, "UTC decoded");
    check(!memcmp(alm, untouched_alm, sizeof(alm)), id, "almanac written");
    check(!memcmp(ion, untouched, sizeof(ion)), id, "ionosphere written");
    check(!memcmp(utc, untouched, sizeof(utc)), id, "UTC written");
}

static const eph_t *find_record(const nav_t *nav, int sat, gtime_t toe, int iodc) {
    for (int i = 0; i < nav->n; i++) {
        const eph_t *eph = &nav->eph[i];
        if (eph->sat == sat && eph->type == 0 && eph->iodc == iodc &&
            fabs(timediff(eph->toe, toe)) < 1e-6) {
            return eph;
        }
    }
    return NULL;
}

int main(int argc, char **argv) {
    nav_t nav = {0};
    if (argc != 2) {
        fprintf(stderr, "usage: %s <rinex-nav-file> <frames\n", argv[0]);
        return 1;
    }
    if (readrnx(argv[1], 1, "", NULL, &nav, NULL) < 0) {
        fprintf(stderr, "readrnx failed: %s\n", argv[1]);
        return 1;
    }

    char line[1024];
    long frames[2] = {0}, rollovers = 0;
    while (fgets(line, sizeof(line), stdin)) {
        char system[8], id[96];
        int prn, toe_week, iodc, start_week, length = 0;
        double toe_s, start_s;
        if (sscanf(line, "%4[A-Za-z]%d,%d,%lf,%d,%d,%lf%n", system, &prn, &toe_week, &toe_s, &iodc,
                   &start_week, &start_s, &length) != 7) {
            fprintf(stderr, "malformed frame: %s", line);
            return 1;
        }
        int qzss = !strcmp(system, "Qzss");
        snprintf(id, sizeof(id), "%.*s", length, line);

        /* Parity of every word, chained through D29* and D30* of the preceding word. */
        uint8_t buff[NWORD * 3];
        uint32_t previous = 0;
        const char *p = line + length;
        for (int i = 0; i < NWORD; i++) {
            char *end;
            if (*p != ',') {
                fprintf(stderr, "malformed words: %s\n", id);
                return 1;
            }
            uint32_t word = (uint32_t)strtoul(p + 1, &end, 16);
            p = end;
            check(decode_word((previous << 30) | word, buff + i * 3), id, "parity");
            previous = word & 3;
        }
        check(previous == 0, id, "frame tail");

        for (int i = 0; i < 5; i++) {
            const uint8_t *subframe = buff + i * 30;
            uint32_t tow_count = (uint32_t)(start_s / 6.0 + i + 1) % 100800;
            check(getbitu(subframe, 0, 8) == 0x8B, id, "preamble");
            check(getbitu(subframe, 24, 17) == tow_count, id, "TOW count");
            check(getbitu(subframe, 43, 3) == (uint32_t)i + 1, id, "subframe ID");
        }

        const eph_t *src = find_record(&nav, satno(qzss ? SYS_QZS : SYS_GPS, prn),
                                       gpst2time(toe_week, toe_s), iodc);
        eph_t dec = {0};
        if (!src || !decode_frame(buff, &dec, NULL, NULL, NULL)) {
            check(0, id, src ? "decode_frame" : "source record not found");
            continue;
        }
        compare_ephemeris(&dec, src, gpst2time(start_week, start_s), id);
        check_no_side_data(buff, id);
        frames[qzss]++;
        rollovers += toe_week != start_week;
    }

    printf("frames: GPS %ld, QZSS %ld (%ld with toe in an adjacent week); mismatches: %ld\n",
           frames[0], frames[1], rollovers, failures);
    printf("max error [LSB]:");
    for (int i = 0; i < NREAL; i++) {
        printf(" %s %.2g", real_names[i], max_error[i]);
    }
    printf("\n");
    freenav(&nav, 0xFF);
    return failures || !frames[0] || !frames[1];
}
