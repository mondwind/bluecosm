//! Where this computer is, through the system's location service, and the time zone there.

use std::{sync::LazyLock, time::Duration};

use futures::StreamExt as _;
use tzf_rs::EmbeddedFinder;
use zbus::{Connection, OwnedObjectPath, Proxy, connection};

use crate::locale::clock;

const SERVICE: &str = "org.freedesktop.GeoClue2";
/// The name that the service knows this program by. Its settings have to allow it.
const NAME: &str = "org.bluecosm.Shell";
const AGENT: &str = "/org/freedesktop/GeoClue2/Agent";
/// Enough to know the city
const CITY: u32 = 4;
const PATIENCE: Duration = Duration::from_secs(30);
/// How long the service takes to answer at most, if it does
const MOMENT: Duration = Duration::from_secs(2);
/// How often to look whether the computer has moved
const PAUSE: Duration = Duration::from_secs(30 * 60);

/// The time zone where the computer is
pub async fn zone() -> zbus::Result<String> {
    let found = tokio::time::timeout(PATIENCE, coordinates()).await;
    let nobody = || zbus::Error::Failure("the location didn't come in time".to_owned());
    let (latitude, longitude) = found.map_err(|_| nobody())??;
    Ok(zone_at(latitude, longitude).to_owned())
}

fn zone_at(latitude: f64, longitude: f64) -> &'static str {
    static ZONES: LazyLock<EmbeddedFinder> = LazyLock::new(EmbeddedFinder::new);
    ZONES.get_tz_name(longitude, latitude)
}

async fn coordinates() -> zbus::Result<(f64, f64)> {
    // One of its own, because the service forgets an agent once its connection is gone
    let system = connection::Builder::system().build().await?;
    let manager = "/org/freedesktop/GeoClue2/Manager";
    let manager = Proxy::new(
        &system,
        SERVICE,
        manager,
        "org.freedesktop.GeoClue2.Manager",
    )
    .await?;
    let client = match tokio::time::timeout(MOMENT, client(&system, &manager)).await {
        Ok(client) => client?,
        // The service lets everybody wait while no agent runs, and COSMIC has none
        Err(_) => {
            system.object_server().at(AGENT, Agent).await?;
            manager.call::<_, _, ()>("AddAgent", &(NAME,)).await?;
            client(&system, &manager).await?
        }
    };
    let mut places = client.receive_signal("LocationUpdated").await?;
    client.call::<_, _, ()>("Start", &()).await?;
    let place = places.next().await;
    let gone = || zbus::Error::Failure("the location service went away".into());
    let (_, now): (OwnedObjectPath, OwnedObjectPath) =
        place.ok_or_else(gone)?.body().deserialize()?;
    let place = "org.freedesktop.GeoClue2.Location";
    let place = Proxy::new(&system, SERVICE, now, place).await?;
    let latitude = place.get_property("Latitude").await?;
    Ok((latitude, place.get_property("Longitude").await?))
}

async fn client<'a>(system: &Connection, manager: &Proxy<'_>) -> zbus::Result<Proxy<'a>> {
    let path: OwnedObjectPath = manager.call("CreateClient", &()).await?;
    let client = "org.freedesktop.GeoClue2.Client";
    let client = Proxy::new(system, SERVICE, path, client).await?;
    client.set_property("DesktopId", NAME).await?;
    client.set_property("RequestedAccuracyLevel", CITY).await?;
    Ok(client)
}

/// Stands in for the program that asks whether an app may know the location, for the moment that
/// this one needs it. The service's settings allow this one. Anybody else has to come back when
/// there is somebody to ask.
struct Agent;

#[zbus::interface(name = "org.freedesktop.GeoClue2.Agent")]
impl Agent {
    fn authorize_app(&self, _app: &str, _accuracy: u32) -> (bool, u32) {
        (false, 0)
    }

    #[zbus(property)]
    fn max_accuracy_level(&self) -> u32 {
        CITY
    }
}

/// Changes the time zone when the computer moves to another one, for as long as somebody wants
/// that. Doesn't return.
pub async fn follow() {
    loop {
        if clock::BY_PLACE.read()
            && let Ok(zone) = zone().await
            // Nobody is there to type a password
            && let Err(why) = move_to(&zone, false).await
        {
            eprintln!("The time zone can't follow the location: {why}");
        }
        tokio::time::sleep(PAUSE).await;
    }
}

/// Uses this time zone, unless the computer is in it already.
pub async fn move_to(zone: &str, asks: bool) -> zbus::Result<()> {
    let system = Connection::system().await?;
    if clock::zone(&system).await? == zone {
        return Ok(());
    }
    clock::set_zone(zone, asks).await
}

#[cfg(test)]
mod tests {
    use super::zone_at;

    #[test]
    fn finds_the_time_zone_of_a_place() {
        assert_eq!(zone_at(52.52, 13.40), "Europe/Berlin");
        assert_eq!(zone_at(47.56, 7.59), "Europe/Zurich");
        assert_eq!(zone_at(40.71, -74.0), "America/New_York");
    }
}
