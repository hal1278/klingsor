/* Prints light-time range and range-rate reference values based on MRTKLIB
 * geodist() as CSV. Built and run by generate.sh. */
#include <math.h>
#include <stdio.h>
#include <stdlib.h>

#include "mrtklib/mrtk_coords.h"

#define LIGHT_SPEED 299792458.0
#define EARTH_RATE 7.2921151467E-5
#define EARTH_MU 3.986005E14
#define DEG (3.14159265358979323846 / 180.0)
#define RATE_HALF_STEP 0.1 /* s */

/* Range at reception time offset t (s) from a satellite at ps + vs * t (ECEF)
 * to the fixed receiver rr. geodist() includes the Sagnac correction, so ps and
 * rr are both ECEF coordinates at their own times. */
static double range_at(double t, const double *ps, const double *vs, const double *rr) {
    double rs[3], e[3], tau = 0.0, range = 0.0;

    for (int i = 0; i < 10; i++) {
        for (int j = 0; j < 3; j++) {
            rs[j] = ps[j] + vs[j] * (t - tau);
        }
        range = geodist(rs, rr, e);
        if (range <= 0.0 || !isfinite(range)) {
            fprintf(stderr, "geodist failed: %g\n", range);
            exit(1);
        }
        double next_tau = range / LIGHT_SPEED;
        if (fabs(next_tau - tau) <= 1e-16) {
            return range;
        }
        tau = next_tau;
    }
    fprintf(stderr, "range_at did not converge\n");
    exit(1);
}

/* ECEF state on a circular orbit, rounded to the precision written to the CSV. */
static void satellite(double radius, double inc, double node, double arg, double *ps, double *vs) {
    double n = sqrt(EARTH_MU / (radius * radius * radius));
    double x = radius * cos(arg), y = radius * sin(arg);
    double vx = -n * y, vy = n * x;

    ps[0] = x * cos(node) - y * cos(inc) * sin(node);
    ps[1] = x * sin(node) + y * cos(inc) * cos(node);
    ps[2] = y * sin(inc);
    vs[0] = vx * cos(node) - vy * cos(inc) * sin(node) + EARTH_RATE * ps[1];
    vs[1] = vx * sin(node) + vy * cos(inc) * cos(node) - EARTH_RATE * ps[0];
    vs[2] = vy * sin(inc);
    for (int i = 0; i < 3; i++) {
        ps[i] = round(ps[i] * 1e3) / 1e3;
        vs[i] = round(vs[i] * 1e6) / 1e6;
    }
}

int main(void) {
    static const double receivers[][3] = {
        {-3961905.0, 3348994.0, 3698212.0},  /* Tokyo */
        {6378137.0, 0.0, 0.0},               /* equator */
        {-4646000.0, 2553000.0, -3534000.0}, /* southern hemisphere */
    };
    /* Orbit radius (m) and inclination (deg): GPS, QZSS inclined orbit. */
    static const double orbits[][2] = {{26560000.0, 55.0}, {42164000.0, 40.0}};

    printf("rx_x_m,rx_y_m,rx_z_m,tx_x_m,tx_y_m,tx_z_m,"
           "tx_vx_m_per_s,tx_vy_m_per_s,tx_vz_m_per_s,range_m,range_rate_m_per_s\n");
    for (int r = 0; r < 3; r++) {
        for (int o = 0; o < 2; o++) {
            for (int k = 0; k < 24; k++) {
                const double *rr = receivers[r];
                double ps[3], vs[3], up = 0.0, range, rate;

                satellite(orbits[o][0], orbits[o][1] * DEG, 60.0 * (k % 6) * DEG,
                          (90.0 * (k / 6) + 25.0 * (k % 6)) * DEG, ps, vs);
                for (int i = 0; i < 3; i++) {
                    up += (ps[i] - rr[i]) * rr[i];
                }
                if (up <= 0.0) {
                    continue; /* below the geocentric horizon */
                }
                range = range_at(0.0, ps, vs, rr);
                rate = (range_at(RATE_HALF_STEP, ps, vs, rr) - range_at(-RATE_HALF_STEP, ps, vs, rr)) /
                       (2.0 * RATE_HALF_STEP);
                printf("%.1f,%.1f,%.1f,%.3f,%.3f,%.3f,%.6f,%.6f,%.6f,%.7f,%.7f\n", rr[0], rr[1], rr[2],
                       ps[0], ps[1], ps[2], vs[0], vs[1], vs[2], range, rate);
            }
        }
    }
    return 0;
}
