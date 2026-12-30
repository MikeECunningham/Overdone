// Shared by the main menu, the lobby and each player's pause context.
bool save_cards_open = false;
bool saving_cards = false;
int overwrite_slot = -1;
string overwrite_image;
int writing_slot = -1;
int deleting_slot = -1;
string deleting_image;
FontSetup card_info_font("OpenSans-Regular", 34, vec4(0.94f,0.92f,0.89f,1), true);
FontSetup card_date_font("OpenSans-Regular", 31, vec4(0.81f,0.79f,0.77f,1), true);
string save_notice;

string CardTitle(int slot) { return slot == 0 ? "Autosave" : "Slot " + slot; }

// Only the two visible rows own widgets and textures. Keep previously read
// captions until the next change, never a copy of the saved world or tape.
const int save_rows = 2;
array<int> save_slots;
dictionary save_captions;
int save_first_row = 0;
int save_columns = 4;
string save_extra;
vec4 save_panel(0.038f,0.033f,0.028f,0.94f);
vec4 save_gold(0.96f,0.74f,0.39f,1.0f);
vec4 save_sage(0.62f,0.86f,0.73f,1.0f);
FontSetup save_number_font("edosz", 42, vec4(1.0f,0.82f,0.54f,1.0f), true);
FontSetup save_small_font("OpenSans-Regular", 28, vec4(0.81f,0.79f,0.77f,1), true);
FontSetup save_delete_font("OpenSans-Regular", 29, vec4(1.0f,0.79f,0.71f,1), true);

int SaveRowCount() {
    return (int(save_slots.length()) + save_columns - 1) / save_columns;
}

void ReadSaveIndex() {
    JSON index;
    index.parseString(SessionSaveList());
    JSONValue slots = index.getRoot();
    save_slots.resize(slots.size());
    for(uint i=0; i<slots.size(); ++i) save_slots[i] = slots[i].asInt();
    save_captions.deleteAll();
}

JSONValue SaveCaption(int slot) {
    string data;
    string key = "" + slot;
    if(!save_captions.get(key, data)) {
        data = SessionSaveCard(slot, "summary");
        save_captions.set(key, data);
    }
    JSON doc;
    if(data != "") doc.parseString(data);
    return doc.getRoot();
}

bool BrowsingSaves() {
    return writing_slot < 0 && deleting_slot < 0 && overwrite_slot < 0;
}

void CardRect(IMContainer@ box, string name, vec2 pos, vec2 size, vec4 color, int z=1) {
    IMImage fill(white_background);
    fill.setSize(size);
    fill.setColor(color);
    box.addFloatingElement(fill,name,pos,z);
}

// IMText can measure a label only after the page belongs to the IMGUI.
class CardCaption {
    IMText@ label;
    string face;
    int size;
    float width;
    CardCaption(IMText@ text, FontSetup font, float available) {
        @label = text;
        face = font.fontName;
        size = font.size;
        width = available;
    }

    void Fit() {
        label.updateEngineTextObject();
        if(label.getSizeX() <= width) return;
        label.setFontByName(face, max(18, int(size*width/label.getSizeX())));
        label.updateEngineTextObject();
        if(label.getSizeX() <= width) return;
        // Keep long mod titles readable without cutting through a UTF-8 character.
        string value = label.getText();
        int chars = int(GetCodepointCount(value));
        int keep = max(0, int(chars*width/label.getSizeX())-2);
        while(keep >= 0) {
            label.setText(value.substr(0,GetLengthInBytesForNCodepoints(value,keep))+"...");
            label.updateEngineTextObject();
            if(label.getSizeX() <= width) break;
            --keep;
        }
    }
}
array<CardCaption@> save_labels;

void CardLabel(IMContainer@ box, string name, string value, FontSetup font, float x, float y, float width) {
    IMText label(value,font);
    box.addFloatingElement(label,name,vec2(x,y),6);
    save_labels.insertLast(CardCaption(label,font,width));
}

void CardPicture(IMContainer@ box, JSONValue &in data, float x, float y, float w) {
    // A transferred manifest and timeline can be playable without the JPG.
    string path = data["image"].asString();
    if(!FileExists("Data/" + path)) {
        IMContainer missing(w,w*0.5625f);
        CardRect(missing,"bg",vec2(0),vec2(w,w*0.5625f),vec4(0.10f,0.10f,0.10f,1));
        IMText note("No preview",save_small_font);
        note.setZOrdering(box.getZOrdering()+6);
        missing.setElement(note);
        box.addFloatingElement(missing,"no_preview",vec2(x,y),3);
        return;
    }
    IMImage picture(path);
    picture.setSize(vec2(w,w*0.5625f));
    box.addFloatingElement(picture,"preview",vec2(x,y),3);
}

void CardAction(IMContainer@ box, IMMessage@ message, bool modal = false) {
    if(!modal && !BrowsingSaves()) return;
    box.addLeftMouseClickBehavior(IMFixedMessageOnClick(message),"");
    box.addLeftMouseClickBehavior(button_press_sound,"");
    box.addMouseOverBehavior(button_hover_sound,"");
    // A scaling hover would reflow neighboring cards and steal the cursor.
    box.setBorderColor(save_gold);
    box.setBorderSize(5);
    box.addMouseOverBehavior(show_borders,"");
    AddControllerItem(box,message);
}

void CardDelete(IMDivider@ row, int slot, float height) {
    IMContainer remove("delete_"+slot,132,height);
    CardRect(remove,"bg",vec2(0),vec2(132,height),vec4(0.22f,0.102f,0.078f,0.96f));
    CardLabel(remove,"label","Delete",save_delete_font,22,(height-40)*0.5f,94);
    CardAction(remove,IMMessage("request_delete",slot));
    row.append(remove);
}

void PinnedSaves(IMDivider@ page, float width) {
    IMDivider header(DOHorizontal);
    header.setAlignment(CALeft,CACenter);
    float height = 178.0f;
    if(saving_cards) {
        IMContainer create("new_save",592,height);
        CardRect(create,"bg",vec2(0),vec2(592,height),vec4(0.052f,0.117f,0.098f,0.96f));
        CardRect(create,"accent",vec2(0),vec2(8,height),save_sage,2);
        CardRect(create,"plus_h",vec2(56,83),vec2(84,12),save_sage,3);
        CardRect(create,"plus_v",vec2(92,47),vec2(12,84),save_sage,3);
        CardLabel(create,"label","New save",button_font_large,186,48,380);
        CardAction(create,IMMessage("new_save"));
        header.append(create);
        header.appendSpacer(24);
        width -= 616;
    }
    JSONValue data = SaveCaption(0);
    bool occupied = data.isObject() && data.isMember("image") && data["image"].asString() != "";
    bool load = occupied && !saving_cards;
    if(load) width -= 132;
    IMContainer automatic("save_0",width,height);
    CardRect(automatic,"bg",vec2(0),vec2(width,height),save_panel);
    CardRect(automatic,"accent",vec2(0),vec2(8,height),save_gold,2);
    float left = 46;
    if(occupied) {
        CardPicture(automatic,data,24,17,256);
        left = 312;
    }
    CardLabel(automatic,"title","Autosave",save_number_font,left,20,305);
    if(occupied) {
        CardLabel(automatic,"mode",data["mode"].asString(),card_info_font,left,78,width-left-400);
        CardLabel(automatic,"map",data["map"].asString(),card_date_font,left,121,width-left-45);
        CardLabel(automatic,"date",data["date"].asString(),card_date_font,width-365,28,340);
        if(load) CardAction(automatic,IMMessage("choose_save_card",0));
    } else {
        CardLabel(automatic,"empty","No autosave yet",card_info_font,left,89,width-left-40);
    }
    header.append(automatic);
    if(load) CardDelete(header,0,height);
    page.append(header);
}

void ManualCard(IMDivider@ row, int slot, float width) {
    JSONValue data = SaveCaption(slot);
    bool occupied = data.isObject() && data.isMember("image") && data["image"].asString() != "";
    IMDivider entry(DOVertical);
    entry.setAlignment(CALeft,CATop);
    IMContainer tile("save_"+slot,width,370);
    CardRect(tile,"bg",vec2(0),vec2(width,370),save_panel);
    float title_width = slot < 10000 ? 148.0f : slot < 1000000 ? 190.0f : 224.0f;
    CardLabel(tile,"number",CardTitle(slot),save_number_font,22,4,title_width);
    if(occupied) {
        CardLabel(tile,"mode",data["mode"].asString(),card_date_font,title_width+36,10,width-title_width-58);
        CardPicture(tile,data,(width-464)*0.5f,61,464);
        CardLabel(tile,"map",data["map"].asString(),card_info_font,20,326,width-40);
        CardAction(tile,IMMessage("choose_save_card",slot));
    } else {
        CardLabel(tile,"empty","Save unavailable",card_date_font,26,162,width-52);
    }
    entry.append(tile);
    IMDivider bottom(DOHorizontal);
    bool remove = occupied && !saving_cards;
    float date_width = width - (remove ? 132 : 0);
    IMContainer date(date_width,52);
    CardRect(date,"bg",vec2(0),vec2(date_width,52),save_panel);
    if(occupied) CardLabel(date,"date",data["date"].asString(),save_small_font,20,4,date_width-30);
    bottom.append(date);
    if(remove) CardDelete(bottom,slot,52);
    entry.append(bottom);
    row.append(entry);
}

// The grid stays visible but CardAction and scrolling are disabled while
// confirming. Only these two buttons participate in controller navigation.
void SaveDeletePopup() {
    JSONValue data = SaveCaption(deleting_slot);
    IMContainer panel("delete_save_popup",1280,516);
    // IMUI resolves each floating child's draw order when it is added.
    CardRect(imGUI.getMain(),"delete_dim",vec2(0),imGUI.getMain().getSize(),vec4(0,0,0,.72f),40);
    imGUI.getMain().addFloatingElement(panel,"delete_save_popup",vec2(UNDEFINEDSIZE),41);
    CardRect(panel,"panel",vec2(0),vec2(1280,516),vec4(.055f,.043f,.037f,1));
    CardRect(panel,"accent",vec2(0),vec2(1280,6),save_gold,2);
    CardLabel(panel,"question","Delete " + CardTitle(deleting_slot) + "?",button_font,52,22,1176);
    CardPicture(panel,data,52,132,420);
    CardLabel(panel,"mode",data["mode"].asString(),save_number_font,512,126,710);
    CardLabel(panel,"map",data["map"].asString(),card_info_font,512,200,710);
    CardLabel(panel,"date",data["date"].asString(),card_date_font,512,255,710);
    CardLabel(panel,"warning","This cannot be undone.",save_delete_font,512,326,710);
    for(int i=0; i<2; ++i) {
        string action = i == 0 ? "cancel_save" : "confirm_delete";
        IMContainer button(576,84);
        panel.addFloatingElement(button,action,vec2(52+i*600,398),8);
        CardRect(button,"bg",vec2(0),vec2(576,84),i == 0 ? vec4(.10f,.22f,.19f,1) : vec4(.42f,.12f,.08f,1));
        IMText label(i == 0 ? "Cancel" : "Delete",button_font_small);
        label.setZOrdering(button.getZOrdering()+2);
        button.setAlignment(CACenter,CACenter);
        button.setElement(label);
        CardAction(button,IMMessage(action),true);
    }
    SetCurrentControllerItem(0);
}

void BuildSaveCards() {
    ClearControllerItems();
    gui_elements.resize(0);
    imGUI.clear();
    imGUI.setup();
    if(!IsPlayerMenuContext()) setBackGround();
    save_columns = screenMetrics.screenSize.x < 1000 ? 3 : 4;
    int total = SaveRowCount();
    save_first_row = max(0,min(save_first_row,total-save_rows));
    float width = save_columns == 3 ? 558.0f : 516.0f;
    float gap = 24.0f;
    float span = save_columns*(width+gap)-gap;
    float full = span + (total > save_rows ? 88.0f : 0.0f);
    int first = save_first_row * save_columns;
    int last = min(int(save_slots.length()),first+save_columns*save_rows);
    IMDivider page(DOVertical);
    page.setAlignment(CACenter, CACenter);
    IMContainer heading(full,108);
    CardRect(heading,"bg",vec2(0),vec2(full,91),vec4(0.026f,0.022f,0.019f,0.88f));
    CardLabel(heading,"title",saving_cards ? "Save game" : "Load game",button_font,25,0,540);
    if(last>0) {
        string range = total > save_rows ? "" + (first+1) + " - " + last + " of " : "";
        range += save_slots.length() + (save_slots.length()==1 ? " manual save" : " manual saves");
        float room = min(full-620.0f,max(475.0f,20.0f*range.length()));
        CardLabel(heading,"range",range,card_info_font,full-room-23,27,room);
    }
    page.append(heading);
    PinnedSaves(page,full);
    page.appendSpacer(22);
    IMDivider strip(DOHorizontal);
    strip.setAlignment(CALeft,CATop);
    IMDivider grid("save_grid",DOVertical);
    grid.setAlignment(CALeft,CATop);
    if(last == 0) {
        IMContainer empty(full,202);
        CardRect(empty,"bg",vec2(0),vec2(full,202),save_panel);
        IMText note("No manual saves yet",button_font_small);
        note.setZOrdering(6);
        empty.setElement(note);
        grid.append(empty);
    }
    for(int i=first; i<last; i+=save_columns) {
        if(i>first) grid.appendSpacer(22);
        IMDivider row(DOHorizontal);
        row.setAlignment(CALeft,CATop);
        for(int j=i; j<i+save_columns && j<last; ++j) {
            if(j>i) row.appendSpacer(gap);
            ManualCard(row,save_slots[j],width);
        }
        if(i+save_columns>last) row.appendSpacer((i+save_columns-last)*(width+gap));
        grid.append(row);
    }
    strip.append(grid);
    if(total > save_rows) {
        strip.appendSpacer(24);
        if(BrowsingSaves()) {
            AddScrollBar(strip,64.0f,866.0f,total,save_rows,save_first_row);
            ConfigureControllerScrollRegion(grid,save_first_row,save_rows,total);
        } else strip.appendSpacer(64);
    }
    page.append(strip);
    page.appendSpacer(18);
    IMContainer status(full,48);
    if(save_notice != "") {
        CardRect(status,"bg",vec2(0),vec2(full,48),save_panel);
        IMText note(save_notice,card_info_font);
        note.setZOrdering(6);
        status.setElement(note);
    }
    page.append(status);
    IMDivider actions(DOHorizontal);
    if(overwrite_slot >= 0) {
        AddButton("Cancel",actions,"null",button_background_diamond,false,350,15,mouseover_scale_button,IMMessage("cancel_save"));
        AddButton("Replace " + CardTitle(overwrite_slot),actions,"null",button_background_diamond,false,800,15,mouseover_scale_button,IMMessage("confirm_save"));
    } else if(deleting_slot < 0) {
        if(save_extra != "") AddButton(save_extra,actions,"null",button_background_diamond,false,410,15,mouseover_scale_button,IMMessage("save_extra"));
        AddButton("Back",actions,"null",button_background_diamond,false,375,15,mouseover_scale_button,IMMessage("save_back"));
    }
    if(deleting_slot < 0) page.append(actions);
    else page.appendSpacer(85);
    imGUI.getMain().setAlignment(CACenter,CACenter);
    imGUI.getMain().setElement(page);
    if(deleting_slot >= 0) SaveDeletePopup();
    for(uint i=0; i<save_labels.length(); ++i) save_labels[i].Fit();
    save_labels.resize(0);
    controller_wraparound = false;
}

void OpenSaveCards(bool writing, string extra = "") {
    save_cards_open = true;
    saving_cards = writing;
    save_extra = extra;
    save_first_row = 0;
    active_slider = -1;
    deleting_slot = -1;
    deleting_image = "";
    overwrite_image = "";
    overwrite_slot = -1;
    writing_slot = -1;
    save_notice = "";
    ReadSaveIndex();
    BuildSaveCards();
}

void ScrollSaveCards(int amount, bool follow) {
    if(!BrowsingSaves()) return;
    int next = max(0,min(save_first_row + amount,SaveRowCount()-save_rows));
    if(next == save_first_row) return;
    int column = 0;
    if(follow) {
        string name = GetCurrentControllerItemName();
        for(int i=save_first_row*save_columns; i<min(int(save_slots.length()),(save_first_row+save_rows)*save_columns); ++i)
            if(name == "save_"+save_slots[i] || name == "delete_"+save_slots[i]) column = i%save_columns;
    }
    save_first_row = next;
    BuildSaveCards();
    if(follow) {
        int row = next + (amount > 0 ? save_rows-1 : 0);
        int index = min(int(save_slots.length())-1, row*save_columns+column);
        SetCurrentControllerItem("save_"+save_slots[index]);
    }
}

void UpdateSaveCards() {
    if(writing_slot >= 0 && SessionSaveStatus() != save_notice) {
        writing_slot = -1;
        save_notice = SessionSaveStatus();
        save_first_row = 0;
        ReadSaveIndex();
        BuildSaveCards();
        return;
    }
    if(!BrowsingSaves() || SaveRowCount() <= save_rows) return;
    UpdateMovingSlider();
    if(active_slider >= 0 || (IsPlayerMenuContext() && GetPlayerMenuLocalIndex()!=GetLocalKeyboardPlayerIndex())) return;
    UpdateKeyboardMouse();
}

void ChooseSaveCard(int slot) {
    if(saving_cards) {
        if(slot==0) return;
        if(slot<0) writing_slot = SessionSaveNew();
        else if(SessionSave(slot)) writing_slot = slot;
    } else if(slot>=0 && SessionLoad(slot)) {
        return;
    }
    save_notice = SessionSaveStatus();
    BuildSaveCards();
}

bool CancelSaveCardConfirmation() {
    if(deleting_slot < 0 && overwrite_slot < 0) return false;
    deleting_slot = -1;
    deleting_image = "";
    overwrite_image = "";
    overwrite_slot = -1;
    save_notice = "";
    BuildSaveCards();
    return true;
}

void SaveCardMessage(IMMessage@ msg) {
    if(msg.name == "shift_menu" || msg.name == "controller_scroll") {
        ScrollSaveCards(msg.getInt(0), msg.name == "controller_scroll");
        return;
    }
    if(msg.name == "new_save" && saving_cards && BrowsingSaves()) {
        ChooseSaveCard(-1);
        return;
    }
    if(msg.name == "cancel_save") {
        CancelSaveCardConfirmation();
        return;
    }
    if(deleting_slot >= 0) {
        if(msg.name != "confirm_delete") return;
        SessionDelete(deleting_slot, deleting_image);
        ReadSaveIndex();
        deleting_slot = -1;
        deleting_image = "";
        save_notice = SessionSaveStatus();
    } else if(msg.name == "request_delete" && !saving_cards && overwrite_slot < 0 && writing_slot < 0) {
        int slot = msg.getInt(0);
        deleting_image = SaveCaption(slot)["image"].asString();
        if(deleting_image == "") return;
        deleting_slot = slot;
        save_notice = "";
    } else if(msg.name == "confirm_save" && overwrite_slot >= 0) {
        int slot = overwrite_slot;
        overwrite_slot = -1;
        if(overwrite_image == "" || SessionSaveCard(slot,"image") != overwrite_image) {
            overwrite_image = "";
            save_notice = "This save has changed. Select it again to replace it.";
            ReadSaveIndex();
            BuildSaveCards();
            return;
        }
        overwrite_image = "";
        ChooseSaveCard(slot);
        return;
    } else if(msg.name == "choose_save_card" && overwrite_slot < 0 && writing_slot < 0) {
        int slot = msg.getInt(0);
        if(saving_cards && slot <= 0) return;
        if(saving_cards && SessionSaveExists(slot)) {
            overwrite_image = SaveCaption(slot)["image"].asString();
            overwrite_slot = slot;
            save_notice = "Replace this save?";
        } else {
            ChooseSaveCard(slot);
            return;
        }
    } else {
        return;
    }
    BuildSaveCards();
}
