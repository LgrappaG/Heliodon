"""Krita Python plugin entry point for Heliodon."""

from __future__ import annotations

try:
    from krita import DockWidgetFactory, DockWidgetFactoryBase, Krita

    from .docker import HeliodonDocker

    Krita.instance().addDockWidgetFactory(
        DockWidgetFactory(
            "krita_heliodon_docker",
            DockWidgetFactoryBase.DockRight,
            HeliodonDocker,
        )
    )
except ImportError:
    pass
