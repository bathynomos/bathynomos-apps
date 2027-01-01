pragma Singleton

import QtQuick

// What the trial page shows, in place of what the player has.
QtObject {
    id: root

    readonly property var albums: [["Grand large", "mer"], ["Formes", "kandinsky"], ["Jardin I", "nympheas"], ["Jardin II", "amandier"], ["Au-dessus", "voyageur"], ["Perle", "perle"], ["Or", "baiser"], ["Nuit claire", "nuit"], ["Vent du sud", "fuji"], ["Jardin III", "jatte"]]
    readonly property var films: [["Spring", "spring"], ["Sintel", "sintel"], ["Agent 327", "agent327"], ["Charge", "charge"], ["Cosmos Laundromat", "cosmoslaundromat"], ["Sprite Fright", "spritefright"], ["Tears of Steel", "tearsofsteel"], ["Wing It!", "wingit"], ["Big Buck Bunny", "bigbuckbunny"]]
    readonly property var comics: [["Little Nemo 1", "nemo1"], ["Little Nemo 2", "nemo2"], ["Little Nemo 3", "nemo3"], ["Little Nemo 4", "nemo4"]]

    function entry(from: var, index: int, shape: real, by: string, list: string, reached: real): var {
        const [name, picture] = from[index % from.length];
        // Each address is read for itself, as the covers of a real library are.
        return {
            name,
            by,
            picture,
            shape,
            reached,
            key: `${list}${index}`
        };
    }

    function album(index: int, list: string): var {
        return entry(albums, index, 1, "Nora Sel", list, 0);
    }

    function film(index: int, list: string, reached: real): var {
        return entry(films, index, 1.42, "2019", list, reached);
    }

    function comic(index: int, list: string, reached: real): var {
        return entry(comics, index, 1.366, "Winsor McCay", list, reached);
    }

    readonly property var resumed: [comic(2, "r", 0.35), album(7, "r"), film(0, "r", 0.62), album(8, "r"), comic(0, "r", 0.7), film(4, "r", 0.2), album(5, "r"), film(7, "r", 0.5)]
    readonly property var fresh: Array.from({
        length: 12
    }, (_, index) => index % 3 === 0 ? album(index, "n") : index % 3 === 1 ? film(index, "n", 0) : comic(index, "n", 0))

    function held(medium: string): var {
        return Array.from({
            length: 120
        }, (_, index) => {
            switch (medium) {
            case "music":
            case "podcasts":
                return album(index, medium);
            case "books":
                return comic(index, medium, 0);
            default:
                return film(index, medium, 0);
            }
        });
    }
}
