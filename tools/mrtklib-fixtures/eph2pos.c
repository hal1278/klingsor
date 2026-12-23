/* Prints MRTKLIB eph2pos() satellite positions and clock biases for GPS/QZSS
 * LNAV records as CSV, together with the ephemeris parameters they use.
 * Built and run by generate.sh. */
#include <stdio.h>

#include "mrtklib/mrtk_const.h"
#include "mrtklib/mrtk_eph.h"
#include "mrtklib/mrtk_foundation.h"
#include "mrtklib/mrtk_nav.h"
#include "mrtklib/mrtk_rinex.h"
#include "mrtklib/mrtk_sys.h"
#include "mrtklib/mrtk_time.h"

/* Offsets from toe (s), all exact in binary floating point. */
static const double OFFSETS[] = {-7199.875, -3600.5, -1234.25, -30.0,  -0.125,
                                 0.0,       0.125,   900.75,   3599.5, 7199.875};

int main(int argc, char **argv) {
    if (argc != 2) {
        fprintf(stderr, "usage: %s <rinex-nav-file>\n", argv[0]);
        return 1;
    }

    nav_t nav = {0};
    if (readrnx(argv[1], 1, "", NULL, &nav, NULL) < 0) {
        fprintf(stderr, "readrnx failed: %s\n", argv[1]);
        return 1;
    }

    printf("constellation,prn,iode,iodc,toe_week,toes,toc_week,toc_s,"
           "a,e,i0,omg0,omg,m0,deln,omgd,idot,"
           "crc,crs,cuc,cus,cic,cis,f0,f1,f2,tgd,"
           "offset_s,x_m,y_m,z_m,clock_bias_s\n");

    size_t gps_count = 0;
    size_t qzss_count = 0;
    for (int i = 0; i < nav.n; i++) {
        const eph_t *e = &nav.eph[i];
        int prn = 0;
        int sys = satsys(e->sat, &prn);
        if ((sys != SYS_GPS && sys != SYS_QZS) || e->type != 0) {
            continue;
        }
        if (sys == SYS_GPS) {
            gps_count++;
        } else {
            qzss_count++;
        }
        int toe_week = 0, toc_week = 0;
        double toes = time2gpst(e->toe, &toe_week);
        double toc_s = time2gpst(e->toc, &toc_week);

        for (size_t j = 0; j < sizeof(OFFSETS) / sizeof(OFFSETS[0]); j++) {
            double rs[3] = {0}, dts = 0.0, var = 0.0;
            eph2pos(timeadd(e->toe, OFFSETS[j]), e, rs, &dts, &var);
            /* eph2pos() leaves its outputs untouched when it fails. */
            if (rs[0] == 0.0 && rs[1] == 0.0 && rs[2] == 0.0) {
                fprintf(stderr, "eph2pos failed: sat=%d\n", e->sat);
                return 1;
            }

            printf("%s,%d,%d,%d,%d,%.17g,%d,%.17g,"
                   "%.17g,%.17g,%.17g,%.17g,%.17g,%.17g,%.17g,%.17g,%.17g,"
                   "%.17g,%.17g,%.17g,%.17g,%.17g,%.17g,%.17g,%.17g,%.17g,%.17g,"
                   "%.17g,%.17g,%.17g,%.17g,%.17g\n",
                   sys == SYS_GPS ? "gps" : "qzss", prn, e->iode, e->iodc, toe_week, toes,
                   toc_week, toc_s, e->A, e->e, e->i0, e->OMG0, e->omg, e->M0, e->deln,
                   e->OMGd, e->idot, e->crc, e->crs, e->cuc, e->cus, e->cic, e->cis, e->f0,
                   e->f1, e->f2, e->tgd[0], OFFSETS[j], rs[0], rs[1], rs[2], dts);
        }
    }

    freenav(&nav, 0xFF);
    if (gps_count == 0 || qzss_count == 0) {
        fprintf(stderr, "expected GPS and QZSS LNAV records in %s\n", argv[1]);
        return 1;
    }
    if (fflush(stdout) != 0 || ferror(stdout)) {
        fprintf(stderr, "stdout write failed\n");
        return 1;
    }
    return 0;
}
