set ignore-comments

_default:
    @ujust --list --list-heading $'Available commands:\n' --list-prefix $' - '

import "/usr/share/ublue-os/just/system.just"
import "/usr/share/ublue-os/just/rust.just"
import "/usr/share/ublue-os/just/desktop.just"
import "/usr/share/ublue-os/just/starship.just"
