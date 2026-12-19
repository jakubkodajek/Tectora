// Test oracle: the weighted straight skeleton of CGAL as a roof.
// stdin: per polygon "n" then n lines "x y slope" (edge i from point i,
// counter-clockwise, slope = plan advance per metre of height).
// stdout: per polygon "area length top mismatch" or "FAIL".
#include <CGAL/Exact_predicates_inexact_constructions_kernel.h>
#include <CGAL/Polygon_2.h>
#include <CGAL/create_weighted_straight_skeleton_2.h>
#include <cmath>
#include <cstdio>
#include <iostream>
#include <map>
#include <vector>

typedef CGAL::Exact_predicates_inexact_constructions_kernel K;
typedef K::Point_2 P;
typedef CGAL::Straight_skeleton_2<K> Ss;

int main() {
  int n;
  while (std::cin >> n) {
    std::vector<P> pts;
    std::vector<double> slope(n);
    // CGAL's weight is the time an edge takes per unit of offset, and its
    // list starts with the edge that ends in the first vertex.
    std::vector<std::vector<double>> w(1, std::vector<double>(n));
    for (int i = 0; i < n; i++) {
      double x, y;
      std::cin >> x >> y >> slope[i];
      pts.push_back(P(x, y));
      w[0][(i + 1) % n] = 1.0 / slope[i];
    }
    CGAL::Polygon_2<K> poly(pts.begin(), pts.end());
    std::shared_ptr<Ss> ss;
    try {
      ss = CGAL::create_interior_weighted_straight_skeleton_2(poly, w);
    } catch (...) {
    }
    if (!ss) {
      std::puts("FAIL");
      continue;
    }
    // The height of a point on the plane of contour edge i.
    auto height = [&](int i, const P& q) {
      const P &a = pts[i], &b = pts[(i + 1) % n];
      double ux = b.x() - a.x(), uy = b.y() - a.y(), l = std::hypot(ux, uy);
      double d = (ux * (q.y() - a.y()) - uy * (q.x() - a.x())) / l;
      return d / slope[i];
    };
    auto edge_of = [&](Ss::Halfedge_const_handle border) {
      const P& a = border->opposite()->vertex()->point();
      const P& b = border->vertex()->point();
      auto same = [](const P& p, const P& q) { return CGAL::squared_distance(p, q) < 1e-18; };
      for (int i = 0; i < n; i++) {
        const P &p = pts[i], &q = pts[(i + 1) % n];
        if ((same(a, p) && same(b, q)) || (same(a, q) && same(b, p))) return i;
      }
      return -1;
    };
    std::map<Ss::Face_const_handle, int> owner;
    double area = 0, top = 0, mismatch = 0;
    std::map<Ss::Vertex_const_handle, double> z;
    for (auto f = ss->faces_begin(); f != ss->faces_end(); ++f) {
      Ss::Halfedge_const_handle h0 = f->halfedge(), h = h0;
      Ss::Halfedge_const_handle border = h0;
      do {
        if (h->is_border() || h->opposite()->is_border()) border = h;
        h = h->next();
      } while (h != h0);
      // The face's defining contour edge is its own border halfedge.
      int e = edge_of(f->halfedge());
      if (e < 0) e = edge_of(border);
      owner[f] = e;
      std::vector<std::array<double, 3>> ring;
      h = h0;
      do {
        const P& q = h->vertex()->point();
        double zz = e < 0 ? 0 : height(e, q);
        auto it = z.find(h->vertex());
        if (it == z.end()) z[h->vertex()] = zz;
        else mismatch = std::max(mismatch, std::fabs(it->second - zz));
        top = std::max(top, zz);
        ring.push_back({q.x(), q.y(), zz});
        h = h->next();
      } while (h != h0);
      double nx = 0, ny = 0, nz = 0;
      for (size_t i = 0; i < ring.size(); i++) {
        auto &a = ring[i], &b = ring[(i + 1) % ring.size()];
        nx += a[1] * b[2] - a[2] * b[1];
        ny += a[2] * b[0] - a[0] * b[2];
        nz += a[0] * b[1] - a[1] * b[0];
      }
      area += 0.5 * std::sqrt(nx * nx + ny * ny + nz * nz);
    }
    double len = 0;
    for (auto h = ss->halfedges_begin(); h != ss->halfedges_end(); ++h) {
      if (!h->is_bisector() || &*h > &*h->opposite()) continue;
      {
        // A seam between two faces of one plane is no roof line.
        int e1 = owner[h->face()], e2 = owner[h->opposite()->face()];
        if (e1 >= 0 && e2 >= 0 && e1 != e2 && std::fabs(slope[e1] - slope[e2]) < 1e-12) {
          const P &a1 = pts[e1], &b1 = pts[(e1 + 1) % n], &a2 = pts[e2], &b2 = pts[(e2 + 1) % n];
          double ux = b1.x() - a1.x(), uy = b1.y() - a1.y(), l = std::hypot(ux, uy);
          double vx = b2.x() - a2.x(), vy = b2.y() - a2.y(), m = std::hypot(vx, vy);
          bool same_way = (ux * vx + uy * vy) / (l * m) > 1 - 1e-12;
          double off = (ux * (a2.y() - a1.y()) - uy * (a2.x() - a1.x())) / l;
          if (same_way && std::fabs(off) < 1e-9) continue;
        }
      }
      auto a = h->vertex(), b = h->opposite()->vertex();
      double dz = z[a] - z[b];
      len += std::sqrt(CGAL::squared_distance(a->point(), b->point()) + dz * dz);
    }
    std::printf("%.9f %.9f %.9f %.3g\n", area, len, top, mismatch);
  }
}
