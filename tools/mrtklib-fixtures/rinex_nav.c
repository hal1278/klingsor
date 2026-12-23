/* Prints MRTKLIB-parsed GPS/QZSS LNAV ephemeris records as CSV.
 * Built and run by generate.sh. */
#include <stdio.h>
#include <stdlib.h>

#include "mrtklib/mrtk_const.h"
#include "mrtklib/mrtk_foundation.h"
#include "mrtklib/mrtk_nav.h"
#include "mrtklib/mrtk_rinex.h"
#include "mrtklib/mrtk_sys.h"
#include "mrtklib/mrtk_time.h"

static int cmp_eph(const void *lhs, const void *rhs) {
    const eph_t *a = (const eph_t *)lhs;
    const eph_t *b = (const eph_t *)rhs;
    int prn_a = 0, prn_b = 0;
    int sys_a = satsys(a->sat, &prn_a);
    int sys_b = satsys(b->sat, &prn_b);
    if (sys_a != sys_b) {
        return sys_a < sys_b ? -1 : 1;
    }
    if (prn_a != prn_b) {
        return prn_a < prn_b ? -1 : 1;
    }
    double dt = timediff(a->toe, b->toe);
    if (dt != 0.0) {
        return dt < 0.0 ? -1 : 1;
    }
    if (a->iode != b->iode) {
        return a->iode < b->iode ? -1 : 1;
    }
    return a->iodc - b->iodc;
}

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

    eph_t *lnav = calloc((size_t)(nav.n > 0 ? nav.n : 1), sizeof(eph_t));
    if (!lnav) {
        fprintf(stderr, "out of memory\n");
        return 1;
    }

    size_t count = 0;
    size_t gps_count = 0;
    size_t qzss_count = 0;
    for (int i = 0; i < nav.n; i++) {
        int prn = 0;
        int sys = satsys(nav.eph[i].sat, &prn);
        if ((sys == SYS_GPS || sys == SYS_QZS) && nav.eph[i].type == 0) {
            lnav[count++] = nav.eph[i];
            if (sys == SYS_GPS) {
                gps_count++;
            } else {
                qzss_count++;
            }
        }
    }
    if (count == 0 || gps_count == 0 || qzss_count == 0) {
        fprintf(stderr, "expected GPS and QZSS LNAV records in %s (got total=%zu gps=%zu qzss=%zu)\n",
                argv[1], count, gps_count, qzss_count);
        free(lnav);
        freenav(&nav, 0xFF);
        return 1;
    }
    qsort(lnav, count, sizeof(eph_t), cmp_eph);

    printf("constellation,prn,iode,iodc,sva,svh,code,flag,"
           "toe_week,toes,toc_week,toc_s,ttr_week,ttr_s,"
           "a,e,i0,omg0,omg,m0,deln,omgd,idot,"
           "crc,crs,cuc,cus,cic,cis,fit,f0,f1,f2,tgd\n");

    for (size_t i = 0; i < count; i++) {
        const eph_t *e = &lnav[i];
        int prn = 0;
        int sys = satsys(e->sat, &prn);
        const char *constellation = sys == SYS_GPS ? "gps" : "qzss";
        int toe_week = 0, toc_week = 0, ttr_week = 0;
        double toes = time2gpst(e->toe, &toe_week);
        double toc_s = time2gpst(e->toc, &toc_week);
        double ttr_s = time2gpst(e->ttr, &ttr_week);

        printf("%s,%d,%d,%d,%d,%d,%d,%d,"
               "%d,%.17g,%d,%.17g,%d,%.17g,"
               "%.17g,%.17g,%.17g,%.17g,%.17g,%.17g,%.17g,%.17g,%.17g,"
               "%.17g,%.17g,%.17g,%.17g,%.17g,%.17g,%.17g,%.17g,%.17g,%.17g,%.17g\n",
               constellation, prn, e->iode, e->iodc, e->sva, e->svh, e->code, e->flag,
               toe_week, toes, toc_week, toc_s, ttr_week, ttr_s,
               e->A, e->e, e->i0, e->OMG0, e->omg, e->M0, e->deln, e->OMGd, e->idot,
               e->crc, e->crs, e->cuc, e->cus, e->cic, e->cis, e->fit,
               e->f0, e->f1, e->f2, e->tgd[0]);
    }

    free(lnav);
    freenav(&nav, 0xFF);
    if (fflush(stdout) != 0 || ferror(stdout)) {
        fprintf(stderr, "stdout write failed\n");
        return 1;
    }
    return 0;
}
