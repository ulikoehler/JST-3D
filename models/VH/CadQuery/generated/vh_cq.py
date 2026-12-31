import math

import cadquery as cq


def _polygon_wire(points):
    return cq.Wire.makePolygon([cq.Vector(*point) for point in points + [points[0]]])


def _rect_corners_xz(cx, cz, width, y):
    half = width / 2.0
    return [
        (cx - half, y, cz - half),
        (cx + half, y, cz - half),
        (cx + half, y, cz + half),
        (cx - half, y, cz + half),
    ]


def _rect_corners_xy(cx, cy, width, z):
    half = width / 2.0
    return [
        (cx - half, cy - half, z),
        (cx + half, cy - half, z),
        (cx + half, cy + half, z),
        (cx - half, cy + half, z),
    ]


def _rect_wire_xz(cx, cz, width, y):
    return _polygon_wire(_rect_corners_xz(cx, cz, width, y))


def _planar_face(points):
    return cq.Face.makeFromWires(_polygon_wire(points))


def _polyhedron_from_rings(rings):
    faces = [_planar_face(list(reversed(rings[0]))), _planar_face(rings[-1])]
    for lower, upper in zip(rings, rings[1:]):
        for index in range(4):
            next_index = (index + 1) % 4
            faces.append(
                _planar_face(
                    [lower[index], lower[next_index], upper[next_index], upper[index]]
                )
            )
    return cq.Solid.makeSolid(cq.Shell.makeShell(faces))


def _frustum_xz(cx, cz, width_a, y_a, width_b, y_b):
    return _polyhedron_from_rings(
        [
            _rect_corners_xz(cx, cz, width_a, y_a),
            _rect_corners_xz(cx, cz, width_b, y_b),
        ]
    )


def _frustum_xy(cx, cy, width_a, z_a, width_b, z_b):
    return _polyhedron_from_rings(
        [
            _rect_corners_xy(cx, cy, width_a, z_a),
            _rect_corners_xy(cx, cy, width_b, z_b),
        ]
    )


def _single_solid(shape):
    if shape.ShapeType() == "Compound":
        solids = shape.Solids()
        if len(solids) == 1:
            return solids[0]
    return shape


def make_plastic_body(
    n,
    P,
    C1,
    H1,
    D1,
    D2,
    Wx1,
    Hx1,
    beta,
    WL1,
    Dlatch,
    fillet_radius,
):
    pin_row_width = (n - 1) * P
    base_width = pin_row_width + 1.95 * 2.0
    latch_length = base_width - WL1 * 2.0

    base = cq.Workplane("XY").box(base_width, D1, C1).translate((0, D1 / 2.0, 0))
    base = base.edges("|Y").fillet(fillet_radius)

    plane = cq.Plane(origin=(0, 0, 0), xDir=(0, 0, -1), normal=(1, 0, 0))
    xstart = C1 / 2.0
    xend = xstart + Dlatch
    chamfer_width = (Dlatch - Wx1) / 2.0
    chamfer_height = chamfer_width / math.tan(beta)
    shoulder_height = H1 - chamfer_height
    points = [
        (xstart, 0.0),
        (xstart, shoulder_height),
        (xstart + chamfer_width, H1),
        (xend - chamfer_width, H1),
        (xend, shoulder_height),
        (xend, shoulder_height - Hx1),
        (xstart + D2, shoulder_height - Hx1),
        (xstart + D2, 0.0),
    ]
    latch = cq.Workplane(plane).polyline(points).close().extrude(latch_length / 2.0, both=True)
    return _single_solid(base.union(latch).val())


def make_straight_pin(cx, cz, Pw, LPinTop, LPinBottom, chamfer_distance, chamfer_angle):
    inset = chamfer_distance
    axial = chamfer_distance * math.tan(chamfer_angle)
    full_width = Pw
    end_width = Pw - 2.0 * inset
    if end_width <= 0:
        raise ValueError("chamfer_distance is too large for the pin width")
    y_bottom = -LPinBottom
    y_bottom_full = y_bottom + axial
    y_top_full = LPinTop - axial
    y_top = LPinTop
    if y_bottom_full >= y_top_full:
        raise ValueError("chamfers overlap along the pin")
    rings = [
        _rect_corners_xz(cx, cz, end_width, y_bottom),
        _rect_corners_xz(cx, cz, full_width, y_bottom_full),
        _rect_corners_xz(cx, cz, full_width, y_top_full),
        _rect_corners_xz(cx, cz, end_width, y_top),
    ]
    return _polyhedron_from_rings(rings)


def _bent_path(cx, z_pin, start_y, finish_z, pin_bottom_length, bend_radius):
    bend_start_y = -pin_bottom_length + bend_radius
    bend_center_z = z_pin + bend_radius
    bend_end_y = -pin_bottom_length
    start = (cx, start_y, z_pin)
    tangent_vertical = (cx, bend_start_y, z_pin)
    tangent_horizontal = (cx, bend_end_y, bend_center_z)
    midpoint = (
        cx,
        bend_start_y - bend_radius / math.sqrt(2.0),
        bend_center_z - bend_radius / math.sqrt(2.0),
    )
    end = (cx, bend_end_y, finish_z)
    edges = [
        cq.Edge.makeLine(start, tangent_vertical),
        cq.Edge.makeThreePointArc(tangent_vertical, midpoint, tangent_horizontal),
        cq.Edge.makeLine(tangent_horizontal, end),
    ]
    return cq.Wire.combine(edges)[0]


def make_bent_pin(
    cx,
    z_pin,
    Pw,
    LPinTop,
    LPinBottom,
    pin_right_angle_length,
    pin_bend_radius,
    chamfer_distance,
    chamfer_angle,
):
    inset = chamfer_distance
    axial = chamfer_distance * math.tan(chamfer_angle)
    end_width = Pw - 2.0 * inset
    if end_width <= 0:
        raise ValueError("chamfer_distance is too large for the pin width")
    if LPinBottom <= pin_bend_radius:
        raise ValueError("LPinBottom must exceed pin_bend_radius")

    top_y = LPinTop
    end_z = z_pin + pin_right_angle_length
    start_y = top_y - axial
    finish_z = end_z - axial
    if finish_z <= z_pin + pin_bend_radius:
        raise ValueError("chamfer overlaps the horizontal bend")

    path = _bent_path(cx, z_pin, start_y, finish_z, LPinBottom, pin_bend_radius)
    profile = _rect_wire_xz(cx, z_pin, Pw, start_y)
    main = cq.Solid.sweep(
        profile,
        [],
        path,
        makeSolid=True,
        isFrenet=False,
        transitionMode="transformed",
    )

    top = _frustum_xz(cx, z_pin, end_width, top_y, Pw, start_y)
    horizontal_end_y = -LPinBottom
    end_cap = _frustum_xy(cx, horizontal_end_y, Pw, finish_z, end_width, end_z)
    return _single_solid(main.fuse(top, end_cap))


def make_model(
    n=2,
    P=3.96,
    C1=6.8,
    H1=9.4,
    O1=2.0,
    D1=3.2,
    Pw=1.14,
    D2=1.3,
    Wx1=1.0,
    Hx1=0.5,
    alpha=math.pi / 2.0,
    beta=math.radians(15.0),
    WL1=1.27,
    Dlatch=1.75,
    pin_total_length=14.6,
    pin_right_angle_length=None,
    pin_bend_radius=2.0,
    fillet_radius=0.4,
    chamfer_distance=0.3,
    chamfer_angle=math.radians(70.0),
    family="straight",
):
    if abs(alpha - math.pi / 2.0) > 1e-9:
        raise ValueError("alpha other than 90 degrees is not represented by this reconstruction")
    n = int(round(n))
    if n < 1:
        raise ValueError("n must be at least 1")

    plastic = make_plastic_body(
        n=n,
        P=P,
        C1=C1,
        H1=H1,
        D1=D1,
        D2=D2,
        Wx1=Wx1,
        Hx1=Hx1,
        beta=beta,
        WL1=WL1,
        Dlatch=Dlatch,
        fillet_radius=fillet_radius,
    )

    LPinTop = 7.7 + D1
    LPinBottom = pin_total_length - LPinTop
    if LPinBottom <= 0:
        raise ValueError("pin_total_length must exceed LPinTop")
    pin_row_half_width = (n - 1) * P / 2.0
    z_pin = -C1 / 2.0 + O1

    pins = []
    for index in range(n):
        x_pin = -pin_row_half_width + index * P
        if family == "straight":
            pin = make_straight_pin(
                x_pin,
                z_pin,
                Pw,
                LPinTop,
                LPinBottom,
                chamfer_distance,
                chamfer_angle,
            )
        elif family == "right_angle":
            if pin_right_angle_length is None:
                raise ValueError("pin_right_angle_length is required for right_angle models")
            pin = make_bent_pin(
                x_pin,
                z_pin,
                Pw,
                LPinTop,
                LPinBottom,
                pin_right_angle_length,
                pin_bend_radius,
                chamfer_distance,
                chamfer_angle,
            )
        else:
            raise ValueError(f"unsupported connector family: {family}")
        pins.append(pin)

    return cq.Compound.makeCompound([plastic] + pins)


def export_model(shape, path):
    cq.exporters.export(cq.Workplane(obj=shape), str(path))
