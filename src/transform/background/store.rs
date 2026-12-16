//! The background model: BiRefNet_dynamic's own weights (MIT), a Swin-L trained at sizes from
//! 256 to 2304 pixels, so a picture keeps its shape on the way in. A PyTorch checkpoint from the
//! project's release, fetched once (see `transform::fetch`).

use crate::transform::fetch::Pinned;

pub const MODEL: Pinned = Pinned {
    label: "the background model",
    host: "github.com",
    path: "/ZhengPeng7/BiRefNet/releases/download/v1/BiRefNet_dynamic-general-epoch_174.pth",
    size: 441_657_146,
    sha256: "f1e6fb2a457b1852303358ccdf02d6ab8a86875396df3b74fb2ca0134d541fb5",
    file: "models/birefnet-dynamic-general-174.pth",
};
